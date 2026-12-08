pub mod sqlite;

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::engine::event::Envelope;

pub use sqlite::SqliteStore;

/// Cursor for keyset pagination (ended_at of the last item returned).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Cursor(pub DateTime<Utc>);

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandSummary {
    pub hand_id: Uuid,
    pub table_id: Uuid,
    pub session_id: Uuid,
    pub shoe_id: Uuid,
    pub schema_version: u32,
    pub started_at: DateTime<Utc>,
    pub ended_at: Option<DateTime<Utc>>,
    /// Voided hands were interrupted mid-play (crash / forced quit).
    pub voided: bool,
    /// Full JSON of HandSettled event data, None if incomplete.
    pub summary_json: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandRecord {
    pub summary: HandSummary,
    pub events: Vec<Envelope>,
}

/// A seat's result row (denormalized for fast player-history queries).
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SeatRecord {
    pub hand_id: Uuid,
    pub player_id: Uuid,
    pub seat: usize,
    pub bet: u32,
    pub net: i64,
}

/// Storage abstraction. Implementations must be `Send + Sync`.
/// Designed to be Postgres-ready: all operations are row-at-a-time with
/// explicit transaction semantics via `begin_hand` / `commit_hand`.
pub trait HandStore: Send + Sync {
    type Error: std::error::Error + Send + Sync + 'static;

    /// Open or create the store (run migrations).
    fn open(path: &str) -> Result<Self, Self::Error>
    where
        Self: Sized;

    /// Called at the start of a hand. Writes the initial summary row (ended_at = NULL).
    fn begin_hand(&self, summary: &HandSummary) -> Result<(), Self::Error>;

    /// Append a single event. `seq` is the absolute sequence number for this hand.
    fn append_event(&self, hand_id: Uuid, seq: u32, envelope: &Envelope)
        -> Result<(), Self::Error>;

    /// Finish a hand: sets ended_at, writes summary JSON and seat rows in one transaction.
    fn commit_hand(
        &self,
        hand_id: Uuid,
        ended_at: DateTime<Utc>,
        summary_json: serde_json::Value,
        seats: &[SeatRecord],
    ) -> Result<(), Self::Error>;

    /// Mark any hands that have no ended_at as voided (called at startup).
    fn void_incomplete_hands(&self) -> Result<u32, Self::Error>;

    /// Newest-first, keyset-paginated list for a player (or all if player_id is None).
    fn list_hands(
        &self,
        player_id: Option<Uuid>,
        session_id: Option<Uuid>,
        cursor: Option<Cursor>,
        limit: u32,
    ) -> Result<Vec<HandSummary>, Self::Error>;

    /// Full hand record: summary + all events.
    fn get_hand(&self, hand_id: Uuid) -> Result<Option<HandRecord>, Self::Error>;
}
