use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::deck::{Card, Rank, Suit};
use crate::rules::Payout;

pub const SCHEMA_VERSION: u32 = 1;

/// Every event emitted by the engine. `seq` is 0-based within a hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Envelope {
    pub seq: u32,
    pub event: Event,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", content = "data")]
pub enum Event {
    HandStarted(HandStarted),
    CardDealt(CardDealt),
    InsuranceOffered(InsuranceOffered),
    InsuranceTaken(InsuranceTaken),
    InsuranceDeclined(InsuranceDeclined),
    PlayerAction(PlayerAction),
    DealerHoleRevealed(DealerHoleRevealed),
    DealerDraw(DealerDraw),
    HandSettled(HandSettled),
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HandStarted {
    pub hand_id: Uuid,
    pub table_id: Uuid,
    pub session_id: Uuid,
    pub shoe_id: Uuid,
    /// Index into the shoe at the moment this hand begins (cards[shoe_pos] is the first card dealt).
    pub shoe_pos: usize,
    pub schema_version: u32,
    /// (player_id, seat_index, bet)
    pub seats: Vec<SeatSpec>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatSpec {
    pub player_id: Uuid,
    pub seat: usize,
    pub bet: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardDealt {
    pub to: Recipient,
    pub card: CardRepr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Recipient {
    Seat { seat: usize, hand_index: usize },
    Dealer,
}

/// Serializable card — mirrors `deck::Card` but owned (serde-friendly).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CardRepr {
    pub rank: Rank,
    pub suit: Suit,
}

impl From<Card> for CardRepr {
    fn from(c: Card) -> Self {
        CardRepr {
            rank: c.rank,
            suit: c.suit,
        }
    }
}

impl From<CardRepr> for Card {
    fn from(r: CardRepr) -> Self {
        Card::new(r.rank, r.suit)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InsuranceOffered {
    pub max_bet: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InsuranceTaken {
    pub seat: usize,
    pub amount: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InsuranceDeclined {
    pub seat: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayerAction {
    pub seat: usize,
    pub hand_index: usize,
    pub action: Action,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Hit,
    Stand,
    Double,
    Split,
    Surrender,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DealerHoleRevealed {
    pub card: CardRepr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DealerDraw {
    pub card: CardRepr,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HandSettled {
    pub results: Vec<SeatResult>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SeatResult {
    pub seat: usize,
    pub player_id: Uuid,
    pub outcome: Outcome,
    /// Net chips won/lost (positive = won, negative = lost).
    pub net: i64,
    /// Insurance net (0 if no insurance).
    pub insurance_net: i64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Outcome {
    Win,
    Lose,
    Push,
    Blackjack { payout: Payout },
    Surrender,
    DealerBlackjack,
}
