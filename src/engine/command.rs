use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Commands are the external inputs that drive the engine.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Command {
    /// Start a new hand. Seats: (player_id, bet).
    StartHand { seats: Vec<(Uuid, u32)> },
    /// Take insurance (seat index, amount — must be <= initial_bet/2).
    TakeInsurance { seat: usize, amount: u32 },
    /// Decline insurance for this seat.
    DeclineInsurance { seat: usize },
    /// Player hits on (seat, hand_index).
    Hit { seat: usize, hand_index: usize },
    /// Player stands on (seat, hand_index).
    Stand { seat: usize, hand_index: usize },
    /// Player doubles on (seat, hand_index).
    Double { seat: usize, hand_index: usize },
    /// Player splits on (seat, hand_index).
    Split { seat: usize, hand_index: usize },
    /// Player surrenders on (seat, hand_index).
    Surrender { seat: usize, hand_index: usize },
    /// Internal: advance dealer turn (called by engine loop, not by player).
    AdvanceDealer,
}
