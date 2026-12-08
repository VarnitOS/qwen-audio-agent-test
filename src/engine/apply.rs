use uuid::Uuid;

use super::{
    command::Command,
    error::EngineError,
    event::{
        Action, CardDealt, DealerDraw, DealerHoleRevealed, Envelope, Event, HandSettled,
        HandStarted, InsuranceDeclined, InsuranceOffered, InsuranceTaken, Outcome, PlayerAction,
        SeatResult, SeatSpec, SCHEMA_VERSION,
    },
    state::{DealerState, HandState, Phase, SeatState, ShoeState, TableState},
};
use crate::rules::{blackjack_payout, insurance_payout, surrender_recovery};

pub fn apply(
    mut state: TableState,
    cmd: Command,
) -> Result<(TableState, Vec<Envelope>), EngineError> {
    let mut events: Vec<Event> = Vec::new();

    match cmd {
        Command::StartHand { seats } => {
            if state.phase != Phase::Idle {
                return Err(EngineError::InvalidPhase(
                    "StartHand requires Idle phase".into(),
                ));
            }
            if seats.is_empty() {
                return Err(EngineError::ActionNotAllowed(
                    "at least one seat required".into(),
                ));
            }
            for (_, bet) in &seats {
                let min = state.settings.min_bet;
                let max = state.settings.max_bet;
                if *bet < min || *bet > max {
                    return Err(EngineError::BetOutOfRange(format!(
                        "bet {} outside [{}, {}]",
                        bet, min, max
                    )));
                }
            }
            if state.shoe.needs_reshuffle() {
                state.shoe = build_shoe(state.settings.num_decks);
            }

            let hand_id = Uuid::new_v4();
            let shoe_pos = state.shoe.pos;

            let seat_specs: Vec<SeatSpec> = seats
                .iter()
                .enumerate()
                .map(|(i, (pid, bet))| SeatSpec {
                    player_id: *pid,
                    seat: i,
                    bet: *bet,
                })
                .collect();

            events.push(Event::HandStarted(HandStarted {
                hand_id,
                table_id: state.table_id,
                session_id: state.session_id,
                shoe_id: state.shoe.shoe_id,
                shoe_pos,
                schema_version: SCHEMA_VERSION,
                seats: seat_specs.clone(),
            }));

            state.hand_id = Some(hand_id);
            state.dealer = DealerState::default();
            state.dealer.hole_hidden = true;
            state.seats = seats
                .iter()
                .enumerate()
                .map(|(i, (pid, bet))| SeatState::new(*pid, i, *bet))
                .collect();

            // Deal: player cards first, then dealer, alternating (casino order)
            // Round 1: each seat card 1
            for seat_idx in 0..state.seats.len() {
                let card = state.shoe.deal().ok_or(EngineError::ShoeExhausted)?;
                events.push(Event::CardDealt(CardDealt {
                    to: super::event::Recipient::Seat {
                        seat: seat_idx,
                        hand_index: 0,
                    },
                    card: card.into(),
                }));
                state.seats[seat_idx].hands[0].cards.push(card);
            }
            // Dealer upcard
            {
                let card = state.shoe.deal().ok_or(EngineError::ShoeExhausted)?;
                events.push(Event::CardDealt(CardDealt {
                    to: super::event::Recipient::Dealer,
                    card: card.into(),
                }));
                state.dealer.cards.push(card);
            }
            // Round 2: each seat card 2
            for seat_idx in 0..state.seats.len() {
                let card = state.shoe.deal().ok_or(EngineError::ShoeExhausted)?;
                events.push(Event::CardDealt(CardDealt {
                    to: super::event::Recipient::Seat {
                        seat: seat_idx,
                        hand_index: 0,
                    },
                    card: card.into(),
                }));
                state.seats[seat_idx].hands[0].cards.push(card);
            }
            // Dealer hole card (hidden)
            {
                let card = state.shoe.deal().ok_or(EngineError::ShoeExhausted)?;
                events.push(Event::CardDealt(CardDealt {
                    to: super::event::Recipient::Dealer,
                    card: card.into(),
                }));
                state.dealer.cards.push(card);
            }

            // Decide next phase
            if state.dealer.shows_ace() {
                events.push(Event::InsuranceOffered(InsuranceOffered {
                    max_bet: state
                        .seats
                        .iter()
                        .map(|s| s.initial_bet / 2)
                        .max()
                        .unwrap_or(0),
                }));
                state.phase = Phase::InsuranceOffer;
            } else if all_seats_done_or_bj(&state) {
                // All player blackjacks with no dealer ace — go straight to dealer
                let (new_state, mut dealer_events) = reveal_and_run_dealer(state, Vec::new())?;
                state = new_state;
                events.append(&mut dealer_events);
            } else {
                state.phase = advance_player_phase(&state);
            }
        }

        Command::TakeInsurance { seat, amount } => {
            if state.phase != Phase::InsuranceOffer {
                return Err(EngineError::InvalidPhase(
                    "TakeInsurance requires InsuranceOffer phase".into(),
                ));
            }
            let s = state
                .seats
                .get_mut(seat)
                .ok_or(EngineError::InvalidSeat(seat))?;
            let max = s.initial_bet / 2;
            if amount == 0 || amount > max {
                return Err(EngineError::BetOutOfRange(format!(
                    "insurance amount {} must be 1..={}",
                    amount, max
                )));
            }
            s.insurance_bet = Some(amount);
            events.push(Event::InsuranceTaken(InsuranceTaken { seat, amount }));
            state = maybe_advance_from_insurance(state, &mut events)?;
        }

        Command::DeclineInsurance { seat } => {
            if state.phase != Phase::InsuranceOffer {
                return Err(EngineError::InvalidPhase(
                    "DeclineInsurance requires InsuranceOffer phase".into(),
                ));
            }
            let s = state
                .seats
                .get_mut(seat)
                .ok_or(EngineError::InvalidSeat(seat))?;
            s.insurance_bet = Some(0); // 0 = declined
            events.push(Event::InsuranceDeclined(InsuranceDeclined { seat }));
            state = maybe_advance_from_insurance(state, &mut events)?;
        }

        Command::Hit { seat, hand_index } => {
            expect_player_turn(&state, seat, hand_index)?;
            let card = state.shoe.deal().ok_or(EngineError::ShoeExhausted)?;
            events.push(Event::CardDealt(CardDealt {
                to: super::event::Recipient::Seat { seat, hand_index },
                card: card.into(),
            }));
            state.seats[seat].hands[hand_index].cards.push(card);
            state.phase = advance_player_phase(&state);
            maybe_finish_player_turn(&mut state, &mut events)?;
        }

        Command::Stand { seat, hand_index } => {
            expect_player_turn(&state, seat, hand_index)?;
            events.push(Event::PlayerAction(PlayerAction {
                seat,
                hand_index,
                action: Action::Stand,
            }));
            state.seats[seat].hands[hand_index].stood = true;
            state.phase = advance_player_phase(&state);
            maybe_finish_player_turn(&mut state, &mut events)?;
        }

        Command::Double { seat, hand_index } => {
            expect_player_turn(&state, seat, hand_index)?;
            {
                let hand = &state.seats[seat].hands[hand_index];
                if hand.cards.len() != 2 {
                    return Err(EngineError::ActionNotAllowed(
                        "double requires exactly 2 cards".into(),
                    ));
                }
                let hv = hand.score();
                if !state.settings.double_down.allows(hv) {
                    return Err(EngineError::ActionNotAllowed(format!(
                        "double not allowed on {}",
                        hv
                    )));
                }
                if hand.from_split && !state.settings.double_after_split {
                    return Err(EngineError::ActionNotAllowed(
                        "double after split not allowed".into(),
                    ));
                }
            }
            events.push(Event::PlayerAction(PlayerAction {
                seat,
                hand_index,
                action: Action::Double,
            }));
            state.seats[seat].hands[hand_index].bet *= 2;
            state.seats[seat].hands[hand_index].doubled = true;
            let card = state.shoe.deal().ok_or(EngineError::ShoeExhausted)?;
            events.push(Event::CardDealt(CardDealt {
                to: super::event::Recipient::Seat { seat, hand_index },
                card: card.into(),
            }));
            state.seats[seat].hands[hand_index].cards.push(card);
            state.phase = advance_player_phase(&state);
            maybe_finish_player_turn(&mut state, &mut events)?;
        }

        Command::Split { seat, hand_index } => {
            expect_player_turn(&state, seat, hand_index)?;
            {
                let s = &state.seats[seat];
                let hand = &s.hands[hand_index];
                if !hand.is_pair() {
                    return Err(EngineError::ActionNotAllowed(
                        "split requires a pair".into(),
                    ));
                }
                if s.split_count >= state.settings.max_splits {
                    return Err(EngineError::ActionNotAllowed(format!(
                        "max splits ({}) reached",
                        state.settings.max_splits
                    )));
                }
                let is_aces = hand.cards[0].is_ace();
                if is_aces && hand.from_split && !state.settings.resplit_aces {
                    return Err(EngineError::ActionNotAllowed(
                        "re-splitting aces not allowed".into(),
                    ));
                }
            }
            events.push(Event::PlayerAction(PlayerAction {
                seat,
                hand_index,
                action: Action::Split,
            }));
            state.seats[seat].split_count += 1;

            let is_aces = state.seats[seat].hands[hand_index].cards[0].is_ace();
            let bet = state.seats[seat].hands[hand_index].bet;
            let second_card = state.seats[seat].hands[hand_index].cards.remove(1);

            // New card for the hand being split
            let card1 = state.shoe.deal().ok_or(EngineError::ShoeExhausted)?;
            events.push(Event::CardDealt(CardDealt {
                to: super::event::Recipient::Seat { seat, hand_index },
                card: card1.into(),
            }));
            state.seats[seat].hands[hand_index].cards.push(card1);
            state.seats[seat].hands[hand_index].from_split = true;
            if is_aces {
                state.seats[seat].hands[hand_index].stood = true;
            }

            // Build new hand with the split card
            let new_hi = hand_index + 1;
            let mut new_hand = HandState::new(bet);
            new_hand.from_split = true;
            new_hand.cards.push(second_card);
            let card2 = state.shoe.deal().ok_or(EngineError::ShoeExhausted)?;
            events.push(Event::CardDealt(CardDealt {
                to: super::event::Recipient::Seat {
                    seat,
                    hand_index: new_hi,
                },
                card: card2.into(),
            }));
            new_hand.cards.push(card2);
            if is_aces {
                new_hand.stood = true;
            }
            state.seats[seat].hands.insert(new_hi, new_hand);

            state.phase = advance_player_phase(&state);
            maybe_finish_player_turn(&mut state, &mut events)?;
        }

        Command::Surrender { seat, hand_index } => {
            expect_player_turn(&state, seat, hand_index)?;
            if !state.settings.late_surrender {
                return Err(EngineError::ActionNotAllowed(
                    "surrender not allowed at this table".into(),
                ));
            }
            {
                let hand = &state.seats[seat].hands[hand_index];
                if hand.cards.len() != 2 || hand.from_split {
                    return Err(EngineError::ActionNotAllowed(
                        "surrender only on initial 2-card hand, not from split".into(),
                    ));
                }
            }
            events.push(Event::PlayerAction(PlayerAction {
                seat,
                hand_index,
                action: Action::Surrender,
            }));
            state.seats[seat].hands[hand_index].surrendered = true;
            state.phase = advance_player_phase(&state);
            maybe_finish_player_turn(&mut state, &mut events)?;
        }

        Command::AdvanceDealer => {
            if state.phase != Phase::DealerTurn {
                return Err(EngineError::InvalidPhase(
                    "AdvanceDealer requires DealerTurn phase".into(),
                ));
            }
            let (score, is_soft) = state.dealer.value();
            let should_hit =
                score < 17 || (score == 17 && is_soft && state.settings.dealer_hits_soft17);

            if should_hit && !state.dealer.is_bust() {
                let card = state.shoe.deal().ok_or(EngineError::ShoeExhausted)?;
                events.push(Event::DealerDraw(DealerDraw { card: card.into() }));
                state.dealer.cards.push(card);
            } else {
                // Dealer done — settle
                let (new_state, mut settle_evts) = settle(state)?;
                state = new_state;
                events.append(&mut settle_evts);
            }
        }
    }

    let envelopes = wrap(events, &state);
    Ok((state, envelopes))
}

// ── helpers ──────────────────────────────────────────────────────────────────

fn wrap(events: Vec<Event>, _state: &TableState) -> Vec<Envelope> {
    // seq is relative to the hand; we don't track it in state, so callers
    // accumulate starting from wherever the store says the last seq was.
    // For the in-memory path we return 0-based relative seqs and the store
    // adjusts them when persisting.
    events
        .into_iter()
        .enumerate()
        .map(|(i, event)| Envelope {
            seq: i as u32,
            event,
        })
        .collect()
}

fn expect_player_turn(
    state: &TableState,
    seat: usize,
    hand_index: usize,
) -> Result<(), EngineError> {
    match &state.phase {
        Phase::PlayerTurn {
            active_seat,
            active_hand,
        } if *active_seat == seat && *active_hand == hand_index => Ok(()),
        Phase::PlayerTurn {
            active_seat,
            active_hand,
        } => Err(EngineError::InvalidPhase(format!(
            "it is seat {active_seat} hand {active_hand}'s turn"
        ))),
        _ => Err(EngineError::InvalidPhase("not in PlayerTurn phase".into())),
    }
}

fn all_seats_done_or_bj(state: &TableState) -> bool {
    state
        .seats
        .iter()
        .all(|s| s.hands.iter().all(|h| h.is_done()))
}

pub(crate) fn advance_player_phase(state: &TableState) -> Phase {
    for (si, seat) in state.seats.iter().enumerate() {
        for (hi, hand) in seat.hands.iter().enumerate() {
            if !hand.is_done() {
                return Phase::PlayerTurn {
                    active_seat: si,
                    active_hand: hi,
                };
            }
        }
    }
    Phase::DealerTurn
}

fn maybe_finish_player_turn(
    state: &mut TableState,
    events: &mut Vec<Event>,
) -> Result<(), EngineError> {
    if state.phase == Phase::DealerTurn {
        let (new_state, mut dealer_evts) = reveal_and_run_dealer(state.clone(), Vec::new())?;
        *state = new_state;
        events.append(&mut dealer_evts);
    }
    Ok(())
}

fn maybe_advance_from_insurance(
    mut state: TableState,
    events: &mut Vec<Event>,
) -> Result<TableState, EngineError> {
    // All seats have responded (Some = taken or declined, None = not yet offered)
    let all_responded = state.seats.iter().all(|s| s.insurance_bet.is_some());
    if !all_responded {
        return Ok(state);
    }
    // Check dealer BJ now
    if state.dealer.is_blackjack() {
        // Reveal hole, then settle immediately
        let hole = state.dealer.cards[1];
        events.push(Event::DealerHoleRevealed(DealerHoleRevealed {
            card: hole.into(),
        }));
        state.dealer.hole_hidden = false;
        let (new_state, mut settle_evts) = settle(state)?;
        events.append(&mut settle_evts);
        return Ok(new_state);
    }
    // No dealer BJ — proceed to player turns
    state.phase = advance_player_phase(&state);
    Ok(state)
}

fn reveal_and_run_dealer(
    mut state: TableState,
    mut acc: Vec<Event>,
) -> Result<(TableState, Vec<Event>), EngineError> {
    if state.dealer.hole_hidden && state.dealer.cards.len() >= 2 {
        let hole = state.dealer.cards[1];
        acc.push(Event::DealerHoleRevealed(DealerHoleRevealed {
            card: hole.into(),
        }));
        state.dealer.hole_hidden = false;
    }

    // All busted/surrendered → skip dealer draw
    let all_gone = state
        .seats
        .iter()
        .all(|s| s.hands.iter().all(|h| h.is_bust() || h.surrendered));

    if !all_gone {
        loop {
            let (score, is_soft) = state.dealer.value();
            let should_hit =
                score < 17 || (score == 17 && is_soft && state.settings.dealer_hits_soft17);
            if !should_hit || state.dealer.is_bust() {
                break;
            }
            let card = state.shoe.deal().ok_or(EngineError::ShoeExhausted)?;
            acc.push(Event::DealerDraw(DealerDraw { card: card.into() }));
            state.dealer.cards.push(card);
        }
    }

    state.phase = Phase::DealerTurn; // transitional, settle will flip to Settled
    let (new_state, mut settle_evts) = settle(state)?;
    acc.append(&mut settle_evts);
    Ok((new_state, acc))
}

fn settle(mut state: TableState) -> Result<(TableState, Vec<Event>), EngineError> {
    let dealer_score = state.dealer.score();
    let dealer_bj = state.dealer.is_blackjack();
    let dealer_bust = state.dealer.is_bust();

    let mut results: Vec<SeatResult> = Vec::new();

    for seat in &state.seats {
        // A seat may have multiple hands (from splits).
        // Insurance is per-seat, not per-hand.
        let ins_bet = seat.insurance_bet.unwrap_or(0);
        let ins_net: i64 = if ins_bet > 0 {
            if dealer_bj {
                insurance_payout(ins_bet) as i64
            } else {
                -(ins_bet as i64)
            }
        } else {
            0
        };

        let hand_net: i64 = seat
            .hands
            .iter()
            .map(|hand| {
                let bet = hand.bet as i64;
                if hand.surrendered {
                    let recovery = surrender_recovery(hand.bet) as i64;
                    -(bet - recovery)
                } else if hand.is_bust() {
                    -bet
                } else {
                    let player_bj = hand.is_blackjack() && !hand.from_split;
                    if player_bj && dealer_bj {
                        0
                    } else if player_bj {
                        blackjack_payout(hand.bet, state.settings.blackjack_payout) as i64
                    } else if dealer_bj {
                        -bet
                    } else if dealer_bust {
                        bet
                    } else {
                        let ps = hand.score();
                        match ps.cmp(&dealer_score) {
                            std::cmp::Ordering::Greater => bet,
                            std::cmp::Ordering::Less => -bet,
                            std::cmp::Ordering::Equal => 0,
                        }
                    }
                }
            })
            .sum();

        // Pick representative outcome from first hand for the summary.
        let first = &seat.hands[0];
        let outcome = if first.surrendered {
            Outcome::Surrender
        } else if first.is_bust() {
            Outcome::Lose
        } else if first.is_blackjack() && !first.from_split && dealer_bj {
            Outcome::Push
        } else if first.is_blackjack() && !first.from_split {
            Outcome::Blackjack {
                payout: state.settings.blackjack_payout,
            }
        } else if dealer_bj {
            Outcome::DealerBlackjack
        } else if dealer_bust {
            Outcome::Win
        } else {
            let ps = first.score();
            match ps.cmp(&dealer_score) {
                std::cmp::Ordering::Greater => Outcome::Win,
                std::cmp::Ordering::Less => Outcome::Lose,
                std::cmp::Ordering::Equal => Outcome::Push,
            }
        };

        results.push(SeatResult {
            seat: seat.seat,
            player_id: seat.player_id,
            outcome,
            net: hand_net + ins_net,
            insurance_net: ins_net,
        });
    }

    let evt = Event::HandSettled(HandSettled { results });
    state.phase = Phase::Settled;
    Ok((state, vec![evt]))
}

/// Build a fresh shoe from a random seed using `rand_chacha`.
pub fn build_shoe(num_decks: u8) -> ShoeState {
    use rand::RngCore;
    let mut seed = [0u8; 32];
    rand::rng().fill_bytes(&mut seed);
    build_shoe_seeded(num_decks, seed)
}

/// Build a shoe from a specific seed — deterministic.
pub fn build_shoe_seeded(num_decks: u8, seed: [u8; 32]) -> ShoeState {
    use crate::deck::{Card, Rank, Suit};
    use rand::seq::SliceRandom;
    use rand::SeedableRng;
    use rand_chacha::ChaCha8Rng;

    let mut cards: Vec<Card> = Vec::new();
    for _ in 0..num_decks {
        for &suit in &[Suit::Hearts, Suit::Diamonds, Suit::Clubs, Suit::Spades] {
            for &rank in &[
                Rank::Ace,
                Rank::Two,
                Rank::Three,
                Rank::Four,
                Rank::Five,
                Rank::Six,
                Rank::Seven,
                Rank::Eight,
                Rank::Nine,
                Rank::Ten,
                Rank::Jack,
                Rank::Queen,
                Rank::King,
            ] {
                cards.push(Card::new(rank, suit));
            }
        }
    }
    let mut rng = ChaCha8Rng::from_seed(seed);
    cards.shuffle(&mut rng);

    ShoeState {
        shoe_id: Uuid::new_v4(),
        seed,
        num_decks,
        cards,
        pos: 0,
    }
}
