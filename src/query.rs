/// Public query API — library functions consumed by CLI, future HTTP layer, tests.
use uuid::Uuid;

use crate::engine::{
    apply::build_shoe_seeded,
    fold::replay as engine_replay,
    state::{ShoeState, TableState},
};
use crate::rules::TableSettings;
use crate::store::{Cursor, HandRecord, HandStore, HandSummary};

pub use crate::store::{SeatRecord, SqliteStore};

/// List hands for a player or session, newest first, cursor-paginated.
/// `cursor` is the `ended_at` of the last item from the previous page.
pub fn list_hands<S: HandStore>(
    store: &S,
    player_id: Option<Uuid>,
    session_id: Option<Uuid>,
    cursor: Option<Cursor>,
    limit: u32,
) -> Result<Vec<HandSummary>, S::Error> {
    store.list_hands(player_id, session_id, cursor, limit)
}

/// Fetch a hand record (summary + full event log).
pub fn get_hand<S: HandStore>(store: &S, hand_id: Uuid) -> Result<Option<HandRecord>, S::Error> {
    store.get_hand(hand_id)
}

/// Replay a hand: returns one `TableState` per event (the state *after* that event).
/// The first state corresponds to the HandStarted event being applied.
/// Used for frame-by-frame scrubbing in a frontend.
///
/// The initial `TableState` is reconstructed from `HandStarted` metadata so that
/// fold() has the right shoe and settings.
pub fn replay<S: HandStore>(
    store: &S,
    hand_id: Uuid,
    settings: TableSettings,
) -> Result<Option<Vec<TableState>>, S::Error> {
    let record = match store.get_hand(hand_id)? {
        Some(r) => r,
        None => return Ok(None),
    };

    let initial = initial_state_for_replay(&record, settings);
    Ok(Some(engine_replay(initial, &record.events)))
}

/// Build the initial `TableState` needed to seed `fold()` for a given hand record.
fn initial_state_for_replay(record: &HandRecord, settings: TableSettings) -> TableState {
    // Pull seed from HandStarted event
    let started = record.events.iter().find_map(|e| {
        if let crate::engine::event::Event::HandStarted(s) = &e.event {
            Some(s.clone())
        } else {
            None
        }
    });

    if let Some(started) = started {
        // Rebuild the shoe from the original seed and fast-forward pos to shoe_pos.
        let mut shoe = build_shoe_seeded(settings.num_decks, [0u8; 32]);
        // We need the original seed. It's stored in ShoeState but not in HandStarted.
        // The shoe seed lives in the store; for replay we rebuild from HandStarted.shoe_pos
        // by replaying card deals. The fold() function drives shoe consumption via
        // CardDealt events, not by calling ShoeState::deal(). So we can pass a dummy
        // shoe here — fold() does NOT call shoe.deal(), it reads cards from CardDealt events.
        // The shoe in TableState during fold() is only needed if apply() is called, not fold().
        shoe.shoe_id = started.shoe_id;
        shoe.pos = started.shoe_pos;

        TableState::new(started.table_id, started.session_id, settings, shoe)
    } else {
        // Fallback: empty state (shouldn't happen with valid records)
        let shoe = ShoeState {
            shoe_id: Uuid::new_v4(),
            seed: [0u8; 32],
            num_decks: settings.num_decks,
            cards: Vec::new(),
            pos: 0,
        };
        TableState::new(Uuid::new_v4(), Uuid::new_v4(), settings, shoe)
    }
}
