/// Rule tests: splits, doubles, insurance, dealer BJ, pushes, multi-seat settlement.
use qwen_audio_agent_test::deck::{Card, Rank, Suit};
use qwen_audio_agent_test::engine::{
    apply::{apply, build_shoe_seeded},
    command::Command,
    event::{Event, Outcome},
    state::{Phase, ShoeState, TableState},
};
use qwen_audio_agent_test::rules::TableSettings;
use uuid::Uuid;

fn pid(n: u8) -> Uuid {
    Uuid::parse_str(&format!("00000000-0000-0000-0000-{:012}", n)).unwrap()
}

/// Build a table whose shoe is loaded with a specific sequence of cards.
/// Cards are laid out exactly as `deal()` would draw them (index 0 first).
fn table_with_cards(cards: Vec<Card>, settings: TableSettings) -> TableState {
    let shoe = ShoeState {
        shoe_id: Uuid::new_v4(),
        seed: [0u8; 32],
        num_decks: settings.num_decks,
        cards,
        pos: 0,
    };
    TableState::new(Uuid::new_v4(), Uuid::new_v4(), settings, shoe)
}

fn card(rank: Rank) -> Card {
    Card::new(rank, Suit::Spades)
}

// ── Helper: start a hand and get to PlayerTurn, handling insurance if needed ──

fn start_hand(
    state: TableState,
    seats: Vec<(Uuid, u32)>,
) -> (
    TableState,
    Vec<qwen_audio_agent_test::engine::event::Envelope>,
) {
    let (mut state, mut evts) = apply(state, Command::StartHand { seats }).unwrap();

    // Auto-decline insurance for all seats if offered
    if state.phase == Phase::InsuranceOffer {
        for seat_idx in 0..state.seats.len() {
            if state.seats[seat_idx].insurance_bet.is_none() {
                let (new_state, new_evts) =
                    apply(state, Command::DeclineInsurance { seat: seat_idx }).unwrap();
                state = new_state;
                evts.extend(new_evts);
                if state.phase != Phase::InsuranceOffer {
                    break;
                }
            }
        }
    }
    (state, evts)
}

// ── Blackjack 3:2 payout ─────────────────────────────────────────────────────

#[test]
fn player_blackjack_pays_3_to_2() {
    // Deal order: seat0-c1, dealer-upcard, seat0-c2, dealer-hole
    // Seat0 gets A,K = blackjack. Dealer gets 5,9 = 14 (no BJ).
    let cards = vec![
        card(Rank::Ace),  // seat 0 card 1
        card(Rank::Five), // dealer upcard (not ace → no insurance)
        card(Rank::King), // seat 0 card 2
        card(Rank::Nine), // dealer hole
        // dealer draws to reach 17+
        card(Rank::Three), // dealer draws: 5+9+3=17 → stand
    ];
    let state = table_with_cards(cards, TableSettings::default());
    let (final_state, events) = start_hand(state, vec![(pid(1), 100)]);

    // Should have settled immediately (player BJ, no dealer BJ)
    assert_eq!(final_state.phase, Phase::Settled);

    let settled = events
        .iter()
        .find_map(|e| {
            if let Event::HandSettled(s) = &e.event {
                Some(s.clone())
            } else {
                None
            }
        })
        .unwrap();

    assert_eq!(settled.results[0].net, 150, "BJ at 3:2 on $100 bet = +$150");
}

// ── Both blackjack → push ─────────────────────────────────────────────────────

#[test]
fn both_blackjack_is_push() {
    // Seat0: A,K. Dealer: A,K.
    let cards = vec![
        card(Rank::Ace),  // seat 0 c1
        card(Rank::Ace),  // dealer upcard (ace → insurance offered)
        card(Rank::King), // seat 0 c2
        card(Rank::King), // dealer hole
    ];
    let state = table_with_cards(cards, TableSettings::default());
    let (mut state, mut evts) = apply(
        state,
        Command::StartHand {
            seats: vec![(pid(1), 100)],
        },
    )
    .unwrap();

    // Decline insurance — dealer has BJ, game resolves immediately after all respond
    if state.phase == Phase::InsuranceOffer {
        let (ns, ne) = apply(state, Command::DeclineInsurance { seat: 0 }).unwrap();
        state = ns;
        evts.extend(ne);
    }

    assert_eq!(state.phase, Phase::Settled);
    let settled = evts
        .iter()
        .find_map(|e| {
            if let Event::HandSettled(s) = &e.event {
                Some(s.clone())
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(settled.results[0].net, 0, "Both BJ = push, net 0");
    assert!(matches!(settled.results[0].outcome, Outcome::Push));
}

// ── Insurance pays 2:1 when dealer has BJ ─────────────────────────────────────

#[test]
fn insurance_pays_when_dealer_has_blackjack() {
    // Player: 10,8=18. Dealer: A, K = BJ.
    let cards = vec![
        card(Rank::Ten),   // seat 0 c1
        card(Rank::Ace),   // dealer upcard
        card(Rank::Eight), // seat 0 c2
        card(Rank::King),  // dealer hole
    ];
    let state = table_with_cards(cards, TableSettings::default());
    let (mut state, mut evts) = apply(
        state,
        Command::StartHand {
            seats: vec![(pid(1), 100)],
        },
    )
    .unwrap();

    assert_eq!(state.phase, Phase::InsuranceOffer);
    // Take max insurance = $50
    let (ns, ne) = apply(
        state,
        Command::TakeInsurance {
            seat: 0,
            amount: 50,
        },
    )
    .unwrap();
    state = ns;
    evts.extend(ne);

    assert_eq!(state.phase, Phase::Settled);
    let settled = evts
        .iter()
        .find_map(|e| {
            if let Event::HandSettled(s) = &e.event {
                Some(s.clone())
            } else {
                None
            }
        })
        .unwrap();
    // Player loses main bet ($100) but wins insurance ($100 profit on $50 side bet)
    // net = -100 (main) + 100 (insurance) = 0
    assert_eq!(settled.results[0].insurance_net, 100, "Insurance pays 2:1");
    assert_eq!(
        settled.results[0].net, 0,
        "Net zero: main loss offset by insurance"
    );
}

// ── Insurance lost when dealer has no BJ ──────────────────────────────────────

#[test]
fn insurance_lost_when_dealer_no_blackjack() {
    // Dealer shows ace, hole is 2 (not BJ: A+2=soft 13). Player: 10,8=18.
    // Dealer draws T (hard 13), then K (23) → bust. Player wins main, loses insurance.
    let cards = vec![
        card(Rank::Ten),   // seat 0 c1
        card(Rank::Ace),   // dealer upcard
        card(Rank::Eight), // seat 0 c2 → 18
        card(Rank::Two),   // dealer hole → soft 13 (no BJ)
        card(Rank::Ten),   // dealer draws → hard 13
        card(Rank::King),  // dealer draws → 23 (bust)
    ];
    let state = table_with_cards(cards, TableSettings::default());
    let (mut state, mut evts) = apply(
        state,
        Command::StartHand {
            seats: vec![(pid(1), 100)],
        },
    )
    .unwrap();

    assert_eq!(state.phase, Phase::InsuranceOffer);
    let (ns, ne) = apply(
        state,
        Command::TakeInsurance {
            seat: 0,
            amount: 50,
        },
    )
    .unwrap();
    state = ns;
    evts.extend(ne);

    // Now in PlayerTurn — stand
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
        evts.extend(ne);
    }

    assert_eq!(state.phase, Phase::Settled);
    let settled = evts
        .iter()
        .find_map(|e| {
            if let Event::HandSettled(s) = &e.event {
                Some(s.clone())
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(
        settled.results[0].insurance_net, -50,
        "Insurance lost: -$50"
    );
    // Player wins main bet (dealer bust) but loses insurance
    assert_eq!(
        settled.results[0].net, 50,
        "Main win +100, insurance -50 = +50"
    );
}

// ── Split ─────────────────────────────────────────────────────────────────────

#[test]
fn split_creates_two_hands_and_settles_independently() {
    // Seat0 gets 8,8. After split: hand0=8+K=18, hand1=8+5=13.
    // Dealer: 6, 10, 2 = 18.
    // hand0 (18) vs dealer (18) = push. hand1 (13) vs dealer (18) = lose.
    let cards = vec![
        card(Rank::Eight), // seat0 c1
        card(Rank::Six),   // dealer upcard
        card(Rank::Eight), // seat0 c2
        card(Rank::Ten),   // dealer hole
        // After split: new card for hand0, new card for hand1
        card(Rank::King), // hand0 gets King → 18
        card(Rank::Five), // hand1 gets 5 → 13
        // Dealer draws: 6+10=16 → hits
        card(Rank::Two), // dealer: 18, stand
    ];
    let mut settings = TableSettings::default();
    settings.double_after_split = true;
    let state = table_with_cards(cards, settings);
    let (mut state, mut evts) = apply(
        state,
        Command::StartHand {
            seats: vec![(pid(1), 50)],
        },
    )
    .unwrap();

    // Should be PlayerTurn now (dealer shows 6, no BJ risk yet)
    assert!(
        matches!(state.phase, Phase::PlayerTurn { .. }),
        "Expected PlayerTurn, got {:?}",
        state.phase
    );

    // Split
    let (ns, ne) = apply(
        state,
        Command::Split {
            seat: 0,
            hand_index: 0,
        },
    )
    .unwrap();
    state = ns;
    evts.extend(ne);
    assert_eq!(state.seats[0].hands.len(), 2, "Split creates 2 hands");

    // Stand hand 0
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
        evts.extend(ne);
    }
    // Stand hand 1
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
        evts.extend(ne);
    }

    assert_eq!(state.phase, Phase::Settled);
    let settled = evts
        .iter()
        .find_map(|e| {
            if let Event::HandSettled(s) = &e.event {
                Some(s.clone())
            } else {
                None
            }
        })
        .unwrap();
    // hand0=18 push, hand1=13 lose $50 → net = -50
    assert_eq!(
        settled.results[0].net, -50,
        "Push hand 0 ($0) + lose hand 1 (-$50) = -$50"
    );
}

// ── Split aces get one card each ─────────────────────────────────────────────

#[test]
fn split_aces_one_card_each_auto_stand() {
    // Seat0: A,A. Split: each ace gets one card.
    let cards = vec![
        card(Rank::Ace),   // seat0 c1
        card(Rank::Five),  // dealer upcard (no insurance)
        card(Rank::Ace),   // seat0 c2
        card(Rank::Nine),  // dealer hole: 5+9=14
        card(Rank::King),  // ace0 split card → A+K = 21
        card(Rank::Seven), // ace1 split card → A+7 = 18
        // dealer draws: 14 → hits
        card(Rank::Three), // dealer: 17, stand
    ];
    let state = table_with_cards(cards, TableSettings::default());
    let (mut state, mut evts) = start_hand(state, vec![(pid(1), 50)]);

    assert!(matches!(state.phase, Phase::PlayerTurn { .. }));

    // Split aces
    let (ns, ne) = apply(
        state,
        Command::Split {
            seat: 0,
            hand_index: 0,
        },
    )
    .unwrap();
    state = ns;
    evts.extend(ne);

    // Both hands should be stood automatically after getting one card
    assert_eq!(
        state.phase,
        Phase::Settled,
        "Split aces auto-stand → should settle immediately"
    );

    // Verify: A+K from split is NOT a blackjack (from_split=true)
    assert!(state.seats[0].hands[0].from_split);
    assert!(state.seats[0].hands[1].from_split);
}

// ── Double down ───────────────────────────────────────────────────────────────

#[test]
fn double_down_doubles_bet_and_takes_one_card() {
    // Seat0: 6,5=11. Double → gets K = 21.
    // Dealer: 5, 10, 2 = 17.
    let cards = vec![
        card(Rank::Six),  // seat0 c1
        card(Rank::Five), // dealer upcard
        card(Rank::Five), // seat0 c2: 11
        card(Rank::Ten),  // dealer hole: 15
        card(Rank::King), // double card → 21
        // dealer draws: 15 → hits
        card(Rank::Two), // dealer: 17
    ];
    let state = table_with_cards(cards, TableSettings::default());
    let (mut state, mut evts) = start_hand(state, vec![(pid(1), 100)]);

    assert!(matches!(state.phase, Phase::PlayerTurn { .. }));

    let (ns, ne) = apply(
        state,
        Command::Double {
            seat: 0,
            hand_index: 0,
        },
    )
    .unwrap();
    state = ns;
    evts.extend(ne);

    assert_eq!(state.phase, Phase::Settled);
    assert_eq!(state.seats[0].hands[0].bet, 200, "Doubled bet");
    assert_eq!(
        state.seats[0].hands[0].cards.len(),
        3,
        "Exactly 3 cards after double"
    );

    let settled = evts
        .iter()
        .find_map(|e| {
            if let Event::HandSettled(s) = &e.event {
                Some(s.clone())
            } else {
                None
            }
        })
        .unwrap();
    // 21 vs dealer 17 → win $200
    assert_eq!(settled.results[0].net, 200);
}

// ── Surrender ─────────────────────────────────────────────────────────────────

#[test]
fn surrender_returns_half_bet() {
    // Player: 9,6=15. Dealer: 10,8=18.
    let cards = vec![
        card(Rank::Nine),  // seat0 c1
        card(Rank::Ten),   // dealer upcard
        card(Rank::Six),   // seat0 c2: 15
        card(Rank::Eight), // dealer hole: 18
    ];
    let state = table_with_cards(cards, TableSettings::default());
    let (mut state, mut evts) = start_hand(state, vec![(pid(1), 100)]);

    let (ns, ne) = apply(
        state,
        Command::Surrender {
            seat: 0,
            hand_index: 0,
        },
    )
    .unwrap();
    state = ns;
    evts.extend(ne);

    assert_eq!(state.phase, Phase::Settled);
    let settled = evts
        .iter()
        .find_map(|e| {
            if let Event::HandSettled(s) = &e.event {
                Some(s.clone())
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(
        settled.results[0].net, -50,
        "Surrender loses half bet: -$50"
    );
    assert!(matches!(settled.results[0].outcome, Outcome::Surrender));
}

// ── Multi-seat settlement ─────────────────────────────────────────────────────

#[test]
fn multi_seat_independent_settlement() {
    // Seat0: 10,9=19 (wins). Seat1: 5,6=11 (doubles → 10+2+K = no wait...)
    // Let's use: Seat0: K,8=18. Seat1: 5,3=8.
    // Dealer: 10,7=17.
    // Seat0 (18) beats dealer (17) → +bet. Seat1 (8) loses → -bet.
    // Deal order: seat0-c1, seat1-c1, dealer-upcard, seat0-c2, seat1-c2, dealer-hole
    let cards = vec![
        card(Rank::King),  // seat0 c1
        card(Rank::Five),  // seat1 c1
        card(Rank::Ten),   // dealer upcard
        card(Rank::Eight), // seat0 c2 → 18
        card(Rank::Three), // seat1 c2 → 8
        card(Rank::Seven), // dealer hole → 17
    ];
    let state = table_with_cards(cards, TableSettings::default());
    let (mut state, mut evts) = start_hand(state, vec![(pid(1), 100), (pid(2), 50)]);

    // Seat0 stand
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
        evts.extend(ne);
    }
    // Seat1 stand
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
        evts.extend(ne);
    }

    assert_eq!(state.phase, Phase::Settled);
    let settled = evts
        .iter()
        .find_map(|e| {
            if let Event::HandSettled(s) = &e.event {
                Some(s.clone())
            } else {
                None
            }
        })
        .unwrap();

    let s0 = settled.results.iter().find(|r| r.seat == 0).unwrap();
    let s1 = settled.results.iter().find(|r| r.seat == 1).unwrap();

    assert_eq!(s0.net, 100, "Seat0 wins $100");
    assert_eq!(s1.net, -50, "Seat1 loses $50");
}

// ── Dealer bust pays all non-bust players ────────────────────────────────────

#[test]
fn dealer_bust_pays_standing_players() {
    // Player: 10,8=18. Dealer: 10,6=16 → hits 10 = 26 (bust).
    let cards = vec![
        card(Rank::Ten),   // seat0 c1
        card(Rank::Ten),   // dealer upcard
        card(Rank::Eight), // seat0 c2 → 18
        card(Rank::Six),   // dealer hole → 16
        card(Rank::Ten),   // dealer draws → bust 26
    ];
    let state = table_with_cards(cards, TableSettings::default());
    let (mut state, mut evts) = start_hand(state, vec![(pid(1), 100)]);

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
        evts.extend(ne);
    }

    let settled = evts
        .iter()
        .find_map(|e| {
            if let Event::HandSettled(s) = &e.event {
                Some(s.clone())
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(settled.results[0].net, 100, "Dealer bust → player wins bet");
    assert!(matches!(settled.results[0].outcome, Outcome::Win));
}

// ── Push ──────────────────────────────────────────────────────────────────────

#[test]
fn equal_scores_push() {
    // Both 18.
    let cards = vec![
        card(Rank::Ten),   // seat0 c1
        card(Rank::Ten),   // dealer upcard
        card(Rank::Eight), // seat0 c2 → 18
        card(Rank::Eight), // dealer hole → 18
    ];
    let state = table_with_cards(cards, TableSettings::default());
    let (mut state, mut evts) = start_hand(state, vec![(pid(1), 100)]);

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
        evts.extend(ne);
    }

    let settled = evts
        .iter()
        .find_map(|e| {
            if let Event::HandSettled(s) = &e.event {
                Some(s.clone())
            } else {
                None
            }
        })
        .unwrap();
    assert_eq!(settled.results[0].net, 0, "Push returns 0 net");
    assert!(matches!(settled.results[0].outcome, Outcome::Push));
}

// ── Error: invalid action ─────────────────────────────────────────────────────

#[test]
fn double_not_allowed_on_three_cards() {
    let cards = vec![
        card(Rank::Five),  // seat0 c1
        card(Rank::Ten),   // dealer upcard
        card(Rank::Five),  // seat0 c2 → 10
        card(Rank::Seven), // dealer hole
        card(Rank::Ace),   // hit card → 21
    ];
    let state = table_with_cards(cards, TableSettings::default());
    let (mut state, mut evts) = start_hand(state, vec![(pid(1), 50)]);

    // Hit first
    if let Phase::PlayerTurn {
        active_seat,
        active_hand,
    } = state.phase.clone()
    {
        let (ns, ne) = apply(
            state,
            Command::Hit {
                seat: active_seat,
                hand_index: active_hand,
            },
        )
        .unwrap();
        state = ns;
        evts.extend(ne);
    }
    // Try to double — should fail
    if let Phase::PlayerTurn {
        active_seat,
        active_hand,
    } = state.phase.clone()
    {
        let result = apply(
            state,
            Command::Double {
                seat: active_seat,
                hand_index: active_hand,
            },
        );
        assert!(result.is_err(), "Double on 3+ cards must fail");
    }
}
