use chrono::{DateTime, Utc};
/// SQLite implementation of `HandStore`.
///
/// Why rusqlite over sqlx:
///   - Fully synchronous: our library API has no async requirement yet. Adding an
///     async runtime (tokio) for a single-player CLI game is premature.
///   - Bundled feature: no system SQLite needed, compiles anywhere.
///   - sqlx compile-time query checking requires a live DB at build time, adding
///     CI friction with no payoff until we move to Postgres.
///   - Migration path: the `HandStore` trait is kept Postgres-ready. When we add
///     an HTTP layer with async, we can drop in a sqlx implementation behind the
///     same trait.
///
/// Crash semantics: `begin_hand` writes a row with `ended_at = NULL` and
/// `voided = 0` immediately. `commit_hand` sets `ended_at` and flips summary in
/// the same transaction. On startup call `void_incomplete_hands()` to find rows
/// where `ended_at IS NULL` and set `voided = 1`. Those hands are queryable but
/// excluded from stats. We do NOT delete them so the event log is preserved for
/// debugging.
use rusqlite::{params, Connection};
use std::sync::Mutex;
use uuid::Uuid;

use super::{Cursor, HandRecord, HandStore, HandSummary, SeatRecord};
use crate::engine::event::Envelope;

pub struct SqliteStore {
    conn: Mutex<Connection>,
}

impl HandStore for SqliteStore {
    type Error = rusqlite::Error;

    fn open(path: &str) -> Result<Self, Self::Error> {
        let conn = Connection::open(path)?;
        conn.execute_batch(PRAGMAS)?;
        run_migrations(&conn)?;
        Ok(SqliteStore {
            conn: Mutex::new(conn),
        })
    }

    fn begin_hand(&self, summary: &HandSummary) -> Result<(), Self::Error> {
        let conn = self.conn.lock().unwrap();
        conn.execute(
            "INSERT INTO hands (hand_id, table_id, session_id, shoe_id, schema_version, started_at, ended_at, voided, summary_json)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, NULL, 0, NULL)",
            params![
                summary.hand_id.to_string(),
                summary.table_id.to_string(),
                summary.session_id.to_string(),
                summary.shoe_id.to_string(),
                summary.schema_version,
                summary.started_at.to_rfc3339(),
            ],
        )?;
        Ok(())
    }

    fn append_event(
        &self,
        hand_id: Uuid,
        seq: u32,
        envelope: &Envelope,
    ) -> Result<(), Self::Error> {
        let conn = self.conn.lock().unwrap();
        let type_name = event_type_name(envelope);
        let payload = serde_json::to_string(&envelope.event)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;
        conn.execute(
            "INSERT INTO hand_events (hand_id, seq, type, payload) VALUES (?1, ?2, ?3, ?4)",
            params![hand_id.to_string(), seq, type_name, payload],
        )?;
        Ok(())
    }

    fn commit_hand(
        &self,
        hand_id: Uuid,
        ended_at: DateTime<Utc>,
        summary_json: serde_json::Value,
        seats: &[SeatRecord],
    ) -> Result<(), Self::Error> {
        let conn = self.conn.lock().unwrap();
        let tx = conn.unchecked_transaction()?;

        let summary_str = serde_json::to_string(&summary_json)
            .map_err(|e| rusqlite::Error::ToSqlConversionFailure(Box::new(e)))?;

        tx.execute(
            "UPDATE hands SET ended_at = ?1, summary_json = ?2 WHERE hand_id = ?3",
            params![ended_at.to_rfc3339(), summary_str, hand_id.to_string()],
        )?;

        for seat in seats {
            tx.execute(
                "INSERT INTO hand_seats (hand_id, player_id, seat, bet, net) VALUES (?1, ?2, ?3, ?4, ?5)",
                params![
                    hand_id.to_string(),
                    seat.player_id.to_string(),
                    seat.seat as i64,
                    seat.bet as i64,
                    seat.net,
                ],
            )?;
        }

        tx.commit()?;
        Ok(())
    }

    fn void_incomplete_hands(&self) -> Result<u32, Self::Error> {
        let conn = self.conn.lock().unwrap();
        let affected = conn.execute(
            "UPDATE hands SET voided = 1 WHERE ended_at IS NULL AND voided = 0",
            [],
        )?;
        Ok(affected as u32)
    }

    fn list_hands(
        &self,
        player_id: Option<Uuid>,
        session_id: Option<Uuid>,
        cursor: Option<Cursor>,
        limit: u32,
    ) -> Result<Vec<HandSummary>, Self::Error> {
        let conn = self.conn.lock().unwrap();

        // Build query dynamically based on filters.
        // Keyset pagination: ended_at < cursor (newest first).
        // When player_id is given we join hand_seats.
        let (sql, pid_str, sid_str, cursor_str) =
            build_list_query(player_id, session_id, cursor.as_ref(), limit);

        let mut stmt = conn.prepare(&sql)?;
        let rows = stmt.query_map(
            rusqlite::params_from_iter(build_list_params(&pid_str, &sid_str, &cursor_str, limit)),
            row_to_summary,
        )?;

        rows.collect()
    }

    fn get_hand(&self, hand_id: Uuid) -> Result<Option<HandRecord>, Self::Error> {
        let conn = self.conn.lock().unwrap();
        let hid = hand_id.to_string();

        let summary = conn.query_row(
            "SELECT hand_id, table_id, session_id, shoe_id, schema_version, started_at, ended_at, voided, summary_json
             FROM hands WHERE hand_id = ?1",
            params![hid],
            row_to_summary,
        );

        let summary = match summary {
            Ok(s) => s,
            Err(rusqlite::Error::QueryReturnedNoRows) => return Ok(None),
            Err(e) => return Err(e),
        };

        let mut stmt = conn.prepare(
            "SELECT seq, type, payload FROM hand_events WHERE hand_id = ?1 ORDER BY seq ASC",
        )?;
        let envelopes: Result<Vec<Envelope>, _> = stmt
            .query_map(params![hid], |row| {
                let seq: u32 = row.get(0)?;
                let payload: String = row.get(2)?;
                let event: crate::engine::event::Event =
                    serde_json::from_str(&payload).map_err(|e| {
                        rusqlite::Error::FromSqlConversionFailure(
                            2,
                            rusqlite::types::Type::Text,
                            Box::new(e),
                        )
                    })?;
                Ok(Envelope { seq, event })
            })?
            .collect();

        Ok(Some(HandRecord {
            summary,
            events: envelopes?,
        }))
    }
}

// ── SQL helpers ───────────────────────────────────────────────────────────────

const PRAGMAS: &str = "
    PRAGMA journal_mode = WAL;
    PRAGMA foreign_keys = ON;
    PRAGMA synchronous = NORMAL;
";

fn run_migrations(conn: &Connection) -> rusqlite::Result<()> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS schema_migrations (version INTEGER PRIMARY KEY);",
    )?;

    let applied: i64 = conn.query_row(
        "SELECT COUNT(*) FROM schema_migrations WHERE version = 1",
        [],
        |r| r.get(0),
    )?;

    if applied == 0 {
        conn.execute_batch(MIGRATION_1)?;
        conn.execute("INSERT INTO schema_migrations (version) VALUES (1)", [])?;
    }
    Ok(())
}

const MIGRATION_1: &str = "
CREATE TABLE IF NOT EXISTS hands (
    hand_id         TEXT    PRIMARY KEY,
    table_id        TEXT    NOT NULL,
    session_id      TEXT    NOT NULL,
    shoe_id         TEXT    NOT NULL,
    schema_version  INTEGER NOT NULL,
    started_at      TEXT    NOT NULL,
    ended_at        TEXT,
    voided          INTEGER NOT NULL DEFAULT 0,
    summary_json    TEXT
);
CREATE INDEX IF NOT EXISTS idx_hands_session ON hands(session_id, ended_at DESC);

CREATE TABLE IF NOT EXISTS hand_seats (
    hand_id    TEXT    NOT NULL REFERENCES hands(hand_id),
    player_id  TEXT    NOT NULL,
    seat       INTEGER NOT NULL,
    bet        INTEGER NOT NULL,
    net        INTEGER NOT NULL,
    PRIMARY KEY (hand_id, seat)
);
CREATE INDEX IF NOT EXISTS idx_hand_seats_player ON hand_seats(player_id, hand_id);

CREATE TABLE IF NOT EXISTS hand_events (
    hand_id  TEXT    NOT NULL REFERENCES hands(hand_id),
    seq      INTEGER NOT NULL,
    type     TEXT    NOT NULL,
    payload  TEXT    NOT NULL,
    PRIMARY KEY (hand_id, seq)
);
";

fn event_type_name(env: &Envelope) -> &'static str {
    use crate::engine::event::Event::*;
    match &env.event {
        HandStarted(_) => "HandStarted",
        CardDealt(_) => "CardDealt",
        InsuranceOffered(_) => "InsuranceOffered",
        InsuranceTaken(_) => "InsuranceTaken",
        InsuranceDeclined(_) => "InsuranceDeclined",
        PlayerAction(_) => "PlayerAction",
        DealerHoleRevealed(_) => "DealerHoleRevealed",
        DealerDraw(_) => "DealerDraw",
        HandSettled(_) => "HandSettled",
    }
}

fn row_to_summary(row: &rusqlite::Row<'_>) -> rusqlite::Result<HandSummary> {
    let hand_id_str: String = row.get(0)?;
    let table_id_str: String = row.get(1)?;
    let session_id_str: String = row.get(2)?;
    let shoe_id_str: String = row.get(3)?;
    let schema_version: u32 = row.get(4)?;
    let started_at_str: String = row.get(5)?;
    let ended_at_str: Option<String> = row.get(6)?;
    let voided: i64 = row.get(7)?;
    let summary_json_str: Option<String> = row.get(8)?;

    let parse_uuid = |s: String| {
        Uuid::parse_str(&s).map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(0, rusqlite::types::Type::Text, Box::new(e))
        })
    };
    let parse_dt = |s: String| {
        DateTime::parse_from_rfc3339(&s)
            .map(|dt| dt.with_timezone(&Utc))
            .map_err(|e| {
                rusqlite::Error::FromSqlConversionFailure(
                    0,
                    rusqlite::types::Type::Text,
                    Box::new(e),
                )
            })
    };

    let summary_json = summary_json_str
        .map(|s| serde_json::from_str(&s))
        .transpose()
        .map_err(|e| {
            rusqlite::Error::FromSqlConversionFailure(8, rusqlite::types::Type::Text, Box::new(e))
        })?;

    Ok(HandSummary {
        hand_id: parse_uuid(hand_id_str)?,
        table_id: parse_uuid(table_id_str)?,
        session_id: parse_uuid(session_id_str)?,
        shoe_id: parse_uuid(shoe_id_str)?,
        schema_version,
        started_at: parse_dt(started_at_str)?,
        ended_at: ended_at_str.map(parse_dt).transpose()?,
        voided: voided != 0,
        summary_json,
    })
}

fn build_list_query(
    player_id: Option<Uuid>,
    session_id: Option<Uuid>,
    cursor: Option<&Cursor>,
    _limit: u32,
) -> (String, Option<String>, Option<String>, Option<String>) {
    let pid_str = player_id.map(|u| u.to_string());
    let sid_str = session_id.map(|u| u.to_string());
    let cursor_str = cursor.map(|c| c.0.to_rfc3339());

    let mut sql = String::from(
        "SELECT h.hand_id, h.table_id, h.session_id, h.shoe_id, h.schema_version,
                h.started_at, h.ended_at, h.voided, h.summary_json
         FROM hands h",
    );

    if pid_str.is_some() {
        sql.push_str(" JOIN hand_seats hs ON hs.hand_id = h.hand_id");
    }

    sql.push_str(" WHERE h.voided = 0 AND h.ended_at IS NOT NULL");

    if pid_str.is_some() {
        sql.push_str(" AND hs.player_id = ?1");
    }
    if sid_str.is_some() {
        let n = if pid_str.is_some() { "?2" } else { "?1" };
        sql.push_str(&format!(" AND h.session_id = {n}"));
    }
    if cursor_str.is_some() {
        let base = match (pid_str.is_some(), sid_str.is_some()) {
            (true, true) => 3,
            (true, false) | (false, true) => 2,
            (false, false) => 1,
        };
        sql.push_str(&format!(" AND h.ended_at < ?{base}"));
    }

    sql.push_str(" ORDER BY h.ended_at DESC LIMIT ?");

    (sql, pid_str, sid_str, cursor_str)
}

fn build_list_params<'a>(
    pid: &'a Option<String>,
    sid: &'a Option<String>,
    cursor: &'a Option<String>,
    limit: u32,
) -> Vec<Box<dyn rusqlite::types::ToSql>> {
    let mut params: Vec<Box<dyn rusqlite::types::ToSql>> = Vec::new();
    if let Some(p) = pid {
        params.push(Box::new(p.clone()));
    }
    if let Some(s) = sid {
        params.push(Box::new(s.clone()));
    }
    if let Some(c) = cursor {
        params.push(Box::new(c.clone()));
    }
    params.push(Box::new(limit as i64));
    params
}
