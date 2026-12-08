use chrono::Utc;
/// SQLite store integration tests — run against a temp DB.
use tempfile::NamedTempFile;
use uuid::Uuid;

use qwen_audio_agent_test::engine::{
    apply::{apply, build_shoe_seeded},
    command::Command,
    event::{Envelope, Event, SCHEMA_VERSION},
    state::{Phase, TableState},
};
use qwen_audio_agent_test::query;
use qwen_audio_agent_test::rules::TableSettings;
use qwen_audio_agent_test::store::{HandStore, HandSummary, SeatRecord, SqliteStore};

fn temp_store() -> (SqliteStore, NamedTempFile) {
    let f = NamedTempFile::new().unwrap();
    let store = SqliteStore::open(f.path().to_str().unwrap()).unwrap();
    (store, f)
}

fn pid() -> Uuid {
    Uuid::new_v4()
}

fn dummy_summary(hand_id: Uuid) -> HandSummary {
    HandSummary {
        hand_id,
        table_id: Uuid::new_v4(),
        session_id: Uuid::new_v4(),
        shoe_id: Uuid::new_v4(),
        schema_version: SCHEMA_VERSION,
        started_at: Utc::now(),
        ended_at: None,
        voided: false,
        summary_json: None,
    }
}

// ── Basic store / retrieve ────────────────────────────────────────────────────

#[test]
fn begin_and_commit_hand() {
    let (store, _f) = temp_store();
    let hand_id = Uuid::new_v4();
    let mut summary = dummy_summary(hand_id);

    store.begin_hand(&summary).unwrap();

    let seat = SeatRecord {
        hand_id,
        player_id: pid(),
        seat: 0,
        bet: 100,
        net: 150,
    };
    let ended_at = Utc::now();
    store
        .commit_hand(
            hand_id,
            ended_at,
            serde_json::json!({"result":"win"}),
            &[seat],
        )
        .unwrap();

    summary.ended_at = Some(ended_at);
    let record = store.get_hand(hand_id).unwrap().unwrap();
    assert_eq!(record.summary.hand_id, hand_id);
    assert!(record.summary.ended_at.is_some());
}

#[test]
fn append_and_retrieve_events() {
    let (store, _f) = temp_store();
    let hand_id = Uuid::new_v4();
    store.begin_hand(&dummy_summary(hand_id)).unwrap();

    let evt = Envelope {
        seq: 0,
        event: Event::DealerDraw(qwen_audio_agent_test::engine::event::DealerDraw {
            card: qwen_audio_agent_test::engine::event::CardRepr {
                rank: qwen_audio_agent_test::deck::Rank::Ace,
                suit: qwen_audio_agent_test::deck::Suit::Spades,
            },
        }),
    };
    store.append_event(hand_id, 0, &evt).unwrap();

    let record = store.get_hand(hand_id).unwrap().unwrap();
    assert_eq!(record.events.len(), 1);
    assert_eq!(record.events[0].seq, 0);
}

#[test]
fn events_returned_in_seq_order() {
    let (store, _f) = temp_store();
    let hand_id = Uuid::new_v4();
    store.begin_hand(&dummy_summary(hand_id)).unwrap();

    // Insert out of order
    for seq in [2u32, 0, 1] {
        let evt = Envelope {
            seq,
            event: Event::DealerDraw(qwen_audio_agent_test::engine::event::DealerDraw {
                card: qwen_audio_agent_test::engine::event::CardRepr {
                    rank: qwen_audio_agent_test::deck::Rank::Two,
                    suit: qwen_audio_agent_test::deck::Suit::Hearts,
                },
            }),
        };
        store.append_event(hand_id, seq, &evt).unwrap();
    }

    let record = store.get_hand(hand_id).unwrap().unwrap();
    let seqs: Vec<u32> = record.events.iter().map(|e| e.seq).collect();
    assert_eq!(seqs, vec![0, 1, 2]);
}

#[test]
fn void_incomplete_hands() {
    let (store, _f) = temp_store();
    let h1 = Uuid::new_v4();
    let h2 = Uuid::new_v4();
    store.begin_hand(&dummy_summary(h1)).unwrap();
    store.begin_hand(&dummy_summary(h2)).unwrap();

    // Commit h2
    store
        .commit_hand(h2, Utc::now(), serde_json::json!({}), &[])
        .unwrap();

    let voided = store.void_incomplete_hands().unwrap();
    assert_eq!(voided, 1, "Only h1 is incomplete");

    let r1 = store.get_hand(h1).unwrap().unwrap();
    let r2 = store.get_hand(h2).unwrap().unwrap();
    assert!(r1.summary.voided);
    assert!(!r2.summary.voided);
}

#[test]
fn list_hands_excludes_voided_and_incomplete() {
    let (store, _f) = temp_store();
    let player = pid();

    // Complete hand
    let h1 = Uuid::new_v4();
    let mut s1 = dummy_summary(h1);
    store.begin_hand(&s1).unwrap();
    let seat = SeatRecord {
        hand_id: h1,
        player_id: player,
        seat: 0,
        bet: 50,
        net: 50,
    };
    let ended = Utc::now();
    store
        .commit_hand(h1, ended, serde_json::json!({}), &[seat])
        .unwrap();

    // Incomplete hand (crash)
    let h2 = Uuid::new_v4();
    store.begin_hand(&dummy_summary(h2)).unwrap();
    store.void_incomplete_hands().unwrap();

    let hands = store.list_hands(Some(player), None, None, 10).unwrap();
    assert_eq!(hands.len(), 1);
    assert_eq!(hands[0].hand_id, h1);
}

#[test]
fn list_hands_pagination() {
    let (store, _f) = temp_store();
    let player = pid();

    // Insert 5 complete hands
    let mut hand_ids = Vec::new();
    for i in 0..5u32 {
        let hid = Uuid::new_v4();
        hand_ids.push(hid);
        let mut s = dummy_summary(hid);
        store.begin_hand(&s).unwrap();
        let seat = SeatRecord {
            hand_id: hid,
            player_id: player,
            seat: 0,
            bet: 10,
            net: 0,
        };
        let ended = Utc::now() + chrono::Duration::seconds(i as i64);
        store
            .commit_hand(hid, ended, serde_json::json!({}), &[seat])
            .unwrap();
    }

    // Page 1: limit 3
    let page1 = store.list_hands(Some(player), None, None, 3).unwrap();
    assert_eq!(page1.len(), 3);

    // Page 2: cursor from last item on page1
    use qwen_audio_agent_test::store::Cursor;
    let cursor = page1.last().unwrap().ended_at.map(Cursor);
    if let Some(c) = cursor {
        let page2 = store.list_hands(Some(player), None, Some(c), 3).unwrap();
        assert!(page2.len() <= 2, "Should have remaining hands");
        // No overlap
        let p1_ids: std::collections::HashSet<_> = page1.iter().map(|h| h.hand_id).collect();
        for h in &page2 {
            assert!(!p1_ids.contains(&h.hand_id), "Pages must not overlap");
        }
    }
}

// ── Full round-trip: engine → store → replay ─────────────────────────────────

#[test]
fn engine_to_store_to_replay_round_trip() {
    let (store, _f) = temp_store();
    let settings = TableSettings::default();
    let seed = [7u8; 32];
    let shoe = build_shoe_seeded(settings.num_decks, seed);
    let session_id = Uuid::new_v4();
    let table_id = Uuid::new_v4();
    let player = pid();

    let mut state = TableState::new(table_id, session_id, settings.clone(), shoe);

    // Start hand
    let (mut state, evts) = apply(
        state,
        Command::StartHand {
            seats: vec![(player, 10)],
        },
    )
    .unwrap();

    let hand_id = state.hand_id.unwrap();
    let summary = HandSummary {
        hand_id,
        table_id,
        session_id,
        shoe_id: state.shoe.shoe_id,
        schema_version: SCHEMA_VERSION,
        started_at: Utc::now(),
        ended_at: None,
        voided: false,
        summary_json: None,
    };
    store.begin_hand(&summary).unwrap();

    let mut seq = 0u32;
    for env in &evts {
        store.append_event(hand_id, seq, env).unwrap();
        seq += 1;
    }

    // Decline insurance if needed, then stand
    let mut all_evts = evts;
    if state.phase == Phase::InsuranceOffer {
        let (ns, ne) = apply(state, Command::DeclineInsurance { seat: 0 }).unwrap();
        state = ns;
        for env in &ne {
            store.append_event(hand_id, seq, env).unwrap();
            seq += 1;
        }
        all_evts.extend(ne);
    }

    if let Phase::PlayerTurn {
        active_seat,
        active_hand,
    } = state.phase.clone()
    {
        let (ns, ne) = apply(
            state,
            Command::Stand {
                seat: active_seat,
                hand_index: active_hand,
            },
        )
        .unwrap();
        state = ns;
        for env in &ne {
            store.append_event(hand_id, seq, env).unwrap();
            seq += 1;
        }
        all_evts.extend(ne);
    }

    assert_eq!(state.phase, Phase::Settled);

    // Commit
    let settled_evt = all_evts
        .iter()
        .find_map(|e| {
            if let Event::HandSettled(s) = &e.event {
                Some(s.clone())
            } else {
                None
            }
        })
        .unwrap();
    let summary_json = serde_json::to_value(&settled_evt).unwrap();
    let seat_records: Vec<SeatRecord> = settled_evt
        .results
        .iter()
        .map(|r| SeatRecord {
            hand_id,
            player_id: r.player_id,
            seat: r.seat,
            bet: state.seats[r.seat].initial_bet,
            net: r.net,
        })
        .collect();
    store
        .commit_hand(hand_id, Utc::now(), summary_json, &seat_records)
        .unwrap();

    // Replay and verify last state matches live state
    let replayed = query::replay(&store, hand_id, settings).unwrap().unwrap();
    let final_replayed = replayed.last().unwrap();
    assert_eq!(final_replayed.phase, Phase::Settled);
    assert_eq!(
        final_replayed.dealer.score(),
        state.dealer.score(),
        "Replayed dealer score must match live"
    );
    assert_eq!(
        final_replayed.seats[0].hands[0].score(),
        state.seats[0].hands[0].score(),
        "Replayed player score must match live"
    );
}
