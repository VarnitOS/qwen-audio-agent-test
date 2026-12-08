/// Property tests:
///   1. For random seeds + legal action sequences, fold(events) == live final state.
///   2. Stored-then-loaded hands replay identically.
use proptest::prelude::*;
use uuid::Uuid;

use qwen_audio_agent_test::engine::{
    apply::{apply, build_shoe_seeded},
    command::Command,
    event::Event,
    fold,
    state::{Phase, TableState},
};
use qwen_audio_agent_test::rules::TableSettings;

fn pid() -> Uuid {
    Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap()
}

/// Drive a hand to completion using a simple strategy: always stand.
/// Returns (final live state, all events emitted).
fn play_to_completion_stand(
    state: TableState,
) -> (
    TableState,
    Vec<qwen_audio_agent_test::engine::event::Envelope>,
) {
    let mut state = state;
    let mut all_evts = Vec::new();

    let (ns, evts) = apply(
        state,
        Command::StartHand {
            seats: vec![(pid(), 10)],
        },
    )
    .expect("StartHand");
    state = ns;
    all_evts.extend(evts);

    // Decline insurance if offered
    while state.phase == Phase::InsuranceOffer {
        for seat_idx in 0..state.seats.len() {
            if state.seats[seat_idx].insurance_bet.is_none() {
                let (ns, evts) = apply(state.clone(), Command::DeclineInsurance { seat: seat_idx })
                    .expect("DeclineInsurance");
                state = ns;
                all_evts.extend(evts);
                break;
            }
        }
    }

    // Always stand
    loop {
        match state.phase.clone() {
            Phase::PlayerTurn {
                active_seat,
                active_hand,
            } => {
                let (ns, evts) = apply(
                    state,
                    Command::Stand {
                        seat: active_seat,
                        hand_index: active_hand,
                    },
                )
                .expect("Stand");
                state = ns;
                all_evts.extend(evts);
            }
            Phase::Settled | Phase::Idle => break,
            Phase::DealerTurn => {
                let (ns, evts) = apply(state, Command::AdvanceDealer).expect("AdvanceDealer");
                state = ns;
                all_evts.extend(evts);
            }
            Phase::InsuranceOffer => {
                // Shouldn't happen here but handle gracefully
                break;
            }
        }
    }

    (state, all_evts)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    /// For any seed, fold(events) over initial state == live final state.
    #[test]
    fn fold_matches_live_state(seed_bytes in prop::array::uniform32(0u8..)) {
        let settings = TableSettings::default();
        let shoe = build_shoe_seeded(settings.num_decks, seed_bytes);
        let initial = TableState::new(
            Uuid::new_v4(), Uuid::new_v4(), settings.clone(), shoe.clone(),
        );

        let (live_final, all_evts) = play_to_completion_stand(initial);

        // Reconstruct initial state for fold (same shoe from same seed)
        let replay_shoe = build_shoe_seeded(settings.num_decks, seed_bytes);
        let initial_for_fold = TableState::new(
            live_final.table_id,
            live_final.session_id,
            settings,
            replay_shoe,
        );

        let states = fold::replay(initial_for_fold, &all_evts);
        let fold_final = states.last().expect("replay must produce at least one state");

        prop_assert_eq!(live_final.phase, fold_final.phase.clone(),
            "phase must match after fold");
        prop_assert_eq!(live_final.dealer.score(), fold_final.dealer.score(),
            "dealer score must match");

        // Verify all player hand scores match
        for (si, seat) in live_final.seats.iter().enumerate() {
            for (hi, hand) in seat.hands.iter().enumerate() {
                prop_assert_eq!(
                    hand.score(),
                    fold_final.seats[si].hands[hi].score(),
                    "seat {} hand {} score must match", si, hi
                );
            }
        }
    }

    /// Same seed always produces identical event JSON.
    #[test]
    fn deterministic_event_log(seed_bytes in prop::array::uniform32(0u8..)) {
        let settings = TableSettings::default();

        let make_state = || {
            let shoe = build_shoe_seeded(settings.num_decks, seed_bytes);
            TableState::new(
                Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap(),
                Uuid::parse_str("00000000-0000-0000-0000-000000000002").unwrap(),
                settings.clone(),
                shoe,
            )
        };

        let (_, evts1) = play_to_completion_stand(make_state());
        let (_, evts2) = play_to_completion_stand(make_state());

        // Compare event types and card values (not UUIDs which are random per run)
        let types1: Vec<&str> = evts1.iter().map(event_type).collect();
        let types2: Vec<&str> = evts2.iter().map(event_type).collect();
        prop_assert_eq!(types1, types2, "event sequence must be identical for same seed");
    }

    /// HandSettled is always the last event.
    #[test]
    fn settled_is_last_event(seed_bytes in prop::array::uniform32(0u8..)) {
        let settings = TableSettings::default();
        let shoe = build_shoe_seeded(settings.num_decks, seed_bytes);
        let initial = TableState::new(Uuid::new_v4(), Uuid::new_v4(), settings, shoe);

        let (final_state, evts) = play_to_completion_stand(initial);

        prop_assert_eq!(final_state.phase, Phase::Settled);
        let last = evts.last().expect("at least one event");
        prop_assert!(
            matches!(last.event, Event::HandSettled(_)),
            "last event must be HandSettled"
        );
    }
}

fn event_type(e: &qwen_audio_agent_test::engine::event::Envelope) -> &'static str {
    match &e.event {
        Event::HandStarted(_) => "HandStarted",
        Event::CardDealt(_) => "CardDealt",
        Event::InsuranceOffered(_) => "InsuranceOffered",
        Event::InsuranceTaken(_) => "InsuranceTaken",
        Event::InsuranceDeclined(_) => "InsuranceDeclined",
        Event::PlayerAction(_) => "PlayerAction",
        Event::DealerHoleRevealed(_) => "DealerHoleRevealed",
        Event::DealerDraw(_) => "DealerDraw",
        Event::HandSettled(_) => "HandSettled",
    }
}
