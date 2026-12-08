/// Reduce a stream of events back into `TableState`.
/// Used for replay: `fold(initial_state, events) == live state`.
use super::{
    event::{Action, Envelope, Event, Recipient},
    state::{DealerState, HandState, Phase, SeatState, TableState},
};
use crate::engine::apply::advance_player_phase;

pub fn fold(mut state: TableState, envelope: &Envelope) -> TableState {
    match &envelope.event {
        Event::HandStarted(e) => {
            state.hand_id = Some(e.hand_id);
            state.dealer = DealerState::default();
            state.dealer.hole_hidden = true;
            state.seats = e
                .seats
                .iter()
                .map(|spec| SeatState::new(spec.player_id, spec.seat, spec.bet))
                .collect();
            state.phase = Phase::InsuranceOffer; // may be corrected by subsequent events
        }

        Event::CardDealt(e) => {
            let card: crate::deck::Card = e.card.clone().into();
            match e.to {
                Recipient::Dealer => {
                    state.dealer.cards.push(card);
                }
                Recipient::Seat { seat, hand_index } => {
                    // Extend hands vec if needed (split creates new hand_index)
                    let s = &mut state.seats[seat];
                    while s.hands.len() <= hand_index {
                        let bet = s.initial_bet;
                        s.hands.push(HandState::new(bet));
                    }
                    s.hands[hand_index].cards.push(card);
                }
            }
        }

        Event::InsuranceOffered(_) => {
            state.phase = Phase::InsuranceOffer;
        }

        Event::InsuranceTaken(e) => {
            state.seats[e.seat].insurance_bet = Some(e.amount);
        }

        Event::InsuranceDeclined(e) => {
            state.seats[e.seat].insurance_bet = Some(0);
        }

        Event::PlayerAction(e) => {
            match e.action {
                Action::Stand => {
                    state.seats[e.seat].hands[e.hand_index].stood = true;
                }
                Action::Double => {
                    state.seats[e.seat].hands[e.hand_index].bet *= 2;
                    state.seats[e.seat].hands[e.hand_index].doubled = true;
                }
                Action::Split => {
                    state.seats[e.seat].split_count += 1;
                    let is_aces = state.seats[e.seat].hands[e.hand_index].cards[0].is_ace();
                    // Remove second card — the new CardDealt events rebuild the hands
                    if state.seats[e.seat].hands[e.hand_index].cards.len() >= 2 {
                        state.seats[e.seat].hands[e.hand_index].cards.remove(1);
                    }
                    state.seats[e.seat].hands[e.hand_index].from_split = true;
                    if is_aces {
                        state.seats[e.seat].hands[e.hand_index].stood = true;
                    }
                    // Insert placeholder for new hand; CardDealt fills it in
                    let bet = state.seats[e.seat].initial_bet;
                    let new_hi = e.hand_index + 1;
                    let mut new_hand = HandState::new(bet);
                    new_hand.from_split = true;
                    if is_aces {
                        new_hand.stood = true;
                    }
                    state.seats[e.seat].hands.insert(new_hi, new_hand);
                }
                Action::Surrender => {
                    state.seats[e.seat].hands[e.hand_index].surrendered = true;
                }
                Action::Hit => {} // card dealt via CardDealt event
            }
            state.phase = advance_player_phase(&state);
        }

        Event::DealerHoleRevealed(_) => {
            state.dealer.hole_hidden = false;
        }

        Event::DealerDraw(e) => {
            let card: crate::deck::Card = e.card.clone().into();
            state.dealer.cards.push(card);
        }

        Event::HandSettled(_) => {
            state.phase = Phase::Settled;
        }
    }
    state
}

/// Replay a full hand: returns one `TableState` per event (the state *after* applying it).
pub fn replay(initial: TableState, envelopes: &[Envelope]) -> Vec<TableState> {
    let mut states = Vec::with_capacity(envelopes.len());
    let mut current = initial;
    for env in envelopes {
        current = fold(current, env);
        states.push(current.clone());
    }
    states
}
