/// Hand export and share-slug generation.
///
/// ## Share slug design
///
/// Two options were considered:
///
/// 1. **Opaque ID (UUID hand_id)**: simple, no information leakage. The slug is
///    just the hand_id. Looking up a hand requires a database call, which is fine
///    for a hosted service.
///
/// 2. **Content hash (SHA-256 of canonical event JSON)**: allows offline
///    verification that events were not tampered with. But does NOT replace the
///    opaque ID for lookup — you'd still need an index from hash → hand.
///
/// **Decision: opaque UUID slug** (option 1). Rationale:
///   - The seed MUST NOT appear in the slug — it would reveal the entire future of
///     the shoe to any holder of the link, since the shoe persists across hands.
///     The seed is stored server-side only.
///   - A content hash gives tamper-evidence but we don't yet have a threat model
///     that requires it. The event log in the DB is the authority.
///   - The UUID is already random enough (122 bits) to be unguessable.
///   - If tamper-evidence is needed later, add a HMAC over the events signed with
///     a server key — this is strictly better than a content hash.
///
/// ## Export format
///
/// Version 1: `{"v":1, "hand_id": "...", "events": [...]}`.
/// The seed is intentionally omitted from exports. If the full shoe needs to be
/// reproduced (casino audit), use the server-side `ShoeState` with the stored seed.
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::engine::event::Envelope;
use crate::store::HandRecord;

pub const EXPORT_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HandExport {
    /// Schema version for forward-compat parsing.
    pub v: u32,
    pub hand_id: Uuid,
    /// Event log — no seed, no shoe state.
    pub events: Vec<Envelope>,
}

/// Export a hand record to a versioned JSON value.
pub fn export_hand(record: &HandRecord) -> HandExport {
    HandExport {
        v: EXPORT_VERSION,
        hand_id: record.summary.hand_id,
        events: record.events.clone(),
    }
}

/// Export a hand record to a pretty-printed JSON string.
pub fn export_hand_json(record: &HandRecord) -> String {
    let export = export_hand(record);
    serde_json::to_string_pretty(&export).expect("HandExport is always serializable")
}

/// Generate the share slug for a hand (the opaque UUID, URL-safe).
pub fn share_slug(hand_id: Uuid) -> String {
    hand_id.to_string()
}

/// Parse a share slug back to a hand_id (for lookup).
pub fn parse_slug(slug: &str) -> Option<Uuid> {
    Uuid::parse_str(slug).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::event::{Envelope, Event, HandStarted, SeatSpec, SCHEMA_VERSION};

    fn dummy_record() -> HandRecord {
        let hand_id = Uuid::new_v4();
        let envelope = Envelope {
            seq: 0,
            event: Event::HandStarted(HandStarted {
                hand_id,
                table_id: Uuid::new_v4(),
                session_id: Uuid::new_v4(),
                shoe_id: Uuid::new_v4(),
                shoe_pos: 0,
                schema_version: SCHEMA_VERSION,
                seats: vec![SeatSpec {
                    player_id: Uuid::new_v4(),
                    seat: 0,
                    bet: 10,
                }],
            }),
        };
        HandRecord {
            summary: crate::store::HandSummary {
                hand_id,
                table_id: Uuid::new_v4(),
                session_id: Uuid::new_v4(),
                shoe_id: Uuid::new_v4(),
                schema_version: SCHEMA_VERSION,
                started_at: chrono::Utc::now(),
                ended_at: None,
                voided: false,
                summary_json: None,
            },
            events: vec![envelope],
        }
    }

    #[test]
    fn export_round_trips() {
        let record = dummy_record();
        let json = export_hand_json(&record);
        let parsed: HandExport = serde_json::from_str(&json).unwrap();
        assert_eq!(parsed.v, EXPORT_VERSION);
        assert_eq!(parsed.hand_id, record.summary.hand_id);
        assert_eq!(parsed.events.len(), 1);
    }

    #[test]
    fn slug_round_trips() {
        let id = Uuid::new_v4();
        let slug = share_slug(id);
        assert_eq!(parse_slug(&slug), Some(id));
    }

    #[test]
    fn export_has_no_seed() {
        let record = dummy_record();
        let json = export_hand_json(&record);
        assert!(
            !json.contains("seed"),
            "seed must not appear in export JSON"
        );
    }
}
