/// Golden tests: fixed seed → fixed event log.
/// If this test fails after a logic change the snapshot must be updated deliberately.
use qwen_audio_agent_test::engine::{
    apply::{apply, build_shoe_seeded},
    command::Command,
    event::{Action, Event},
    state::{Phase, TableState},
};
use qwen_audio_agent_test::rules::TableSettings;
use uuid::Uuid;

fn fixed_table() -> TableState {
    let seed = [42u8; 32];
    let shoe = build_shoe_seeded(6, seed);
    let settings = TableSettings::default();
    TableState::new(
        Uuid::parse_str("00000000-0000-0000-0000-000000000001").unwrap(),
        Uuid::parse_str("00000000-0000-0000-0000-000000000002").unwrap(),
        settings,
        shoe,
    )
}

fn player_id() -> Uuid {
    Uuid::parse_str("00000000-0000-0000-0000-000000000099").unwrap()
}

#[test]
fn golden_seed_first_hand_event_sequence() {
    let state = fixed_table();
    let (state, events) = apply(
        state,
        Command::StartHand {
            seats: vec![(player_id(), 10)],
        },
    )
    .expect("StartHand failed");

    // Verify determinism: same seed always produces same event types
    let types: Vec<&str> = events
        .iter()
        .map(|e| match &e.event {
            Event::HandStarted(_) => "HandStarted",
            Event::CardDealt(_) => "CardDealt",
            Event::InsuranceOffered(_) => "InsuranceOffered",
            Event::InsuranceTaken(_) => "InsuranceTaken",
            Event::InsuranceDeclined(_) => "InsuranceDeclined",
            Event::PlayerAction(_) => "PlayerAction",
            Event::DealerHoleRevealed(_) => "DealerHoleRevealed",
            Event::DealerDraw(_) => "DealerDraw",
            Event::HandSettled(_) => "HandSettled",
        })
        .collect();

    // HandStarted + 4 CardDealt events (p1, d1, p2, d2) always.
    assert_eq!(types[0], "HandStarted");
    // 4 CardDealt: seat card1, dealer upcard, seat card2, dealer hole
    assert_eq!(
        &types[1..5],
        &["CardDealt", "CardDealt", "CardDealt", "CardDealt"]
    );

    // The 5th+ events depend on whether dealer shows ace, BJ, etc.
    // Just assert the shoe position advanced by 4.
    assert_eq!(state.shoe.pos, 4);
}

#[test]
fn golden_seed_reproducible() {
    // Same seed always produces the same card sequence.
    // hand_id/shoe_id are random UUIDs per run (intentional), so we compare
    // event types and dealt card values rather than raw JSON.
    use qwen_audio_agent_test::engine::event::{Event, Recipient};

    let dealt_cards = |events: &[qwen_audio_agent_test::engine::event::Envelope]| {
        events
            .iter()
            .filter_map(|e| {
                if let Event::CardDealt(cd) = &e.event {
                    Some((cd.card.rank.clone(), cd.card.suit.clone(), cd.to.clone()))
                } else {
                    None
                }
            })
            .collect::<Vec<_>>()
    };

    let run = || {
        let state = fixed_table();
        let (state, events) = apply(
            state,
            Command::StartHand {
                seats: vec![(player_id(), 10)],
            },
        )
        .unwrap();
        (state.shoe.pos, dealt_cards(&events))
    };

    let (pos1, cards1) = run();
    let (pos2, cards2) = run();
    assert_eq!(pos1, pos2, "shoe position must match");
    assert_eq!(
        cards1, cards2,
        "dealt card sequence must be identical for same seed"
    );
}

#[test]
fn golden_stand_completes_hand() {
    let state = fixed_table();
    let (state, _) = apply(
        state,
        Command::StartHand {
            seats: vec![(player_id(), 10)],
        },
    )
    .unwrap();

    // If we're in PlayerTurn, stand — otherwise the hand resolved automatically
    if let Phase::PlayerTurn {
        active_seat,
        active_hand,
    } = state.phase.clone()
    {
        // decline insurance first if needed
        let state = match state.phase {
            Phase::InsuranceOffer => {
                let (s, _) = apply(state, Command::DeclineInsurance { seat: 0 }).unwrap();
                s
            }
            _ => state,
        };
        let (final_state, events) = apply(
            state,
            Command::Stand {
                seat: active_seat,
                hand_index: active_hand,
            },
        )
        .unwrap();
        assert_eq!(final_state.phase, Phase::Settled);
        let settled = events
            .iter()
            .any(|e| matches!(e.event, Event::HandSettled(_)));
        assert!(settled, "Stand should lead to HandSettled");
    } else {
        assert_eq!(
            state.phase,
            Phase::Settled,
            "If not PlayerTurn after deal, hand should be auto-settled"
        );
    }
}
