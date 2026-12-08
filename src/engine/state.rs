use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::deck::Card;
use crate::rules::TableSettings;

/// Phase the engine is currently in for a given hand.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Phase {
    /// No active hand; waiting for bets.
    Idle,
    /// Insurance is being offered (dealer shows ace, before player acts).
    InsuranceOffer,
    /// Players taking turns.
    PlayerTurn {
        active_seat: usize,
        active_hand: usize,
    },
    /// Dealer drawing.
    DealerTurn,
    /// Hand complete, results computed.
    Settled,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableState {
    pub table_id: Uuid,
    pub session_id: Uuid,
    pub settings: TableSettings,
    pub shoe: ShoeState,
    pub hand_id: Option<Uuid>,
    pub phase: Phase,
    pub seats: Vec<SeatState>,
    pub dealer: DealerState,
}

impl TableState {
    pub fn new(table_id: Uuid, session_id: Uuid, settings: TableSettings, shoe: ShoeState) -> Self {
        TableState {
            table_id,
            session_id,
            settings,
            shoe,
            hand_id: None,
            phase: Phase::Idle,
            seats: Vec::new(),
            dealer: DealerState::default(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShoeState {
    pub shoe_id: Uuid,
    pub seed: [u8; 32],
    pub num_decks: u8,
    /// All cards in shuffle order (derived from seed; stored for fold replay).
    pub cards: Vec<Card>,
    /// How many cards have been dealt so far.
    pub pos: usize,
}

impl ShoeState {
    pub fn deal(&mut self) -> Option<Card> {
        if self.pos >= self.cards.len() {
            return None;
        }
        let c = self.cards[self.pos];
        self.pos += 1;
        Some(c)
    }

    pub fn needs_reshuffle(&self) -> bool {
        let penetration = self.pos as f64 / self.cards.len() as f64;
        penetration >= 0.75
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeatState {
    pub player_id: Uuid,
    pub seat: usize,
    pub initial_bet: u32,
    pub hands: Vec<HandState>,
    /// None = not offered yet. Some(0) means declined. Some(n) means taken.
    pub insurance_bet: Option<u32>,
    pub split_count: u8,
}

impl SeatState {
    pub fn new(player_id: Uuid, seat: usize, bet: u32) -> Self {
        SeatState {
            player_id,
            seat,
            initial_bet: bet,
            hands: vec![HandState::new(bet)],
            insurance_bet: None,
            split_count: 0,
        }
    }

    pub fn active_hand_mut(&mut self, hand_index: usize) -> Option<&mut HandState> {
        self.hands.get_mut(hand_index)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandState {
    pub cards: Vec<Card>,
    pub bet: u32,
    pub doubled: bool,
    pub surrendered: bool,
    pub stood: bool,
    pub from_split: bool,
}

impl HandState {
    pub fn new(bet: u32) -> Self {
        HandState {
            cards: Vec::new(),
            bet,
            doubled: false,
            surrendered: false,
            stood: false,
            from_split: false,
        }
    }

    pub fn score(&self) -> u8 {
        self.value().0
    }

    pub fn is_soft(&self) -> bool {
        self.value().1
    }

    pub fn value(&self) -> (u8, bool) {
        let mut total: u16 = 0;
        let mut aces = 0u8;
        for card in &self.cards {
            if card.is_ace() {
                aces += 1;
                total += 11;
            } else {
                total += card.value() as u16;
            }
        }
        let mut soft = aces > 0;
        while total > 21 && aces > 0 {
            total -= 10;
            aces -= 1;
        }
        soft = soft && aces > 0 && total <= 21;
        (total.min(255) as u8, soft)
    }

    pub fn is_bust(&self) -> bool {
        self.score() > 21
    }

    pub fn is_blackjack(&self) -> bool {
        self.cards.len() == 2 && self.score() == 21
    }

    pub fn is_pair(&self) -> bool {
        self.cards.len() == 2 && self.cards[0].rank == self.cards[1].rank
    }

    pub fn is_done(&self) -> bool {
        self.surrendered
            || self.stood
            || self.is_bust()
            || self.is_blackjack()
            || (self.doubled && self.cards.len() >= 3)
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DealerState {
    pub cards: Vec<Card>,
    pub hole_hidden: bool,
}

impl DealerState {
    pub fn reset(&mut self) {
        self.cards.clear();
        self.hole_hidden = true;
    }

    pub fn score(&self) -> u8 {
        self.value().0
    }

    pub fn value(&self) -> (u8, bool) {
        let mut total: u16 = 0;
        let mut aces = 0u8;
        for card in &self.cards {
            if card.is_ace() {
                aces += 1;
                total += 11;
            } else {
                total += card.value() as u16;
            }
        }
        let mut soft = aces > 0;
        while total > 21 && aces > 0 {
            total -= 10;
            aces -= 1;
        }
        soft = soft && aces > 0 && total <= 21;
        (total.min(255) as u8, soft)
    }

    pub fn is_soft(&self) -> bool {
        self.value().1
    }

    pub fn is_blackjack(&self) -> bool {
        self.cards.len() == 2 && self.score() == 21
    }

    pub fn is_bust(&self) -> bool {
        self.score() > 21
    }

    pub fn shows_ace(&self) -> bool {
        self.cards.first().map(|c| c.is_ace()).unwrap_or(false)
    }
}
