//! Persistent call history (call-history spec, v2): last 100 calls.
//!
//! Each row records peer, direction, start time (ISO 8601), duration, the
//! contact name denormalized at log time (so renames don't rewrite history),
//! and — for multi-account attribution — the owning account's AOR
//! (`account_address`). Pruning keeps the table capped.

use rusqlite::{params, Connection};

/// Max rows kept; older entries are pruned on insert.
pub const HISTORY_LIMIT: usize = 100;

/// Call direction as stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    Outgoing,
    Incoming,
    Missed,
}

impl Direction {
    fn as_str(self) -> &'static str {
        match self {
            Direction::Outgoing => "outgoing",
            Direction::Incoming => "incoming",
            Direction::Missed => "missed",
        }
    }

    fn from_str(s: &str) -> Option<Self> {
        match s {
            "outgoing" => Some(Direction::Outgoing),
            "incoming" => Some(Direction::Incoming),
            "missed" => Some(Direction::Missed),
            _ => None,
        }
    }
}

/// One history row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecentCall {
    pub id: i64,
    pub peer: String,
    pub direction: Direction,
    pub started_at: String,
    pub duration_secs: Option<i64>,
    pub contact_name: Option<String>,
    /// Owning account's AOR (multi-account attribution). `None` for rows
    /// written before per-line attribution existed.
    pub account_address: Option<String>,
    /// Failure class of a call that never connected (`CallFailure::as_str`:
    /// "declined", "busy", "notFound", "unreachable", "other"). `None` for
    /// connected/missed/local ends and for rows written before this column.
    pub failure_class: Option<String>,
    /// SIP status code of the failure, when the close carried one.
    pub failure_code: Option<u16>,
    /// The close text as the engine reported it; shown for class "other".
    pub failure_reason: Option<String>,
}

/// True when the `column` column is present in `call_history`.
fn has_column(conn: &Connection, column: &str) -> Result<bool, String> {
    let mut stmt = conn
        .prepare("PRAGMA table_info(call_history)")
        .map_err(|e| format!("cannot inspect call_history: {e}"))?;
    let rows = stmt
        .query_map([], |row| row.get::<_, String>(1))
        .map_err(|e| format!("cannot read call_history schema: {e}"))?;
    for name in rows {
        let name = name.map_err(|e| format!("cannot read call_history column: {e}"))?;
        if name == column {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Create the table if absent (fresh installs gain `account_address` plus the
/// failure columns), then apply the idempotent additive migrations: add each
/// column when an older table does not yet have it. Safe to run on every open.
pub fn create_table(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS call_history (
           id INTEGER PRIMARY KEY AUTOINCREMENT,
           peer TEXT NOT NULL,
           direction TEXT NOT NULL CHECK(direction IN ('outgoing','incoming','missed')),
           started_at TEXT NOT NULL,
           duration_secs INTEGER,
           contact_name TEXT,
           account_address TEXT,
           failure_class TEXT,
           failure_code INTEGER,
           failure_reason TEXT
         );
         CREATE INDEX IF NOT EXISTS idx_history_started ON call_history(started_at DESC);",
    )
    .map_err(|e| format!("cannot create call_history table: {e}"))?;
    // Additive migrations: only ALTER when the column is absent (a blind
    // ALTER errors on every subsequent open).
    for (column, ddl) in [
        (
            "account_address",
            "ALTER TABLE call_history ADD COLUMN account_address TEXT",
        ),
        (
            "failure_class",
            "ALTER TABLE call_history ADD COLUMN failure_class TEXT",
        ),
        (
            "failure_code",
            "ALTER TABLE call_history ADD COLUMN failure_code INTEGER",
        ),
        (
            "failure_reason",
            "ALTER TABLE call_history ADD COLUMN failure_reason TEXT",
        ),
    ] {
        if !has_column(conn, column)? {
            conn.execute(ddl, [])
                .map_err(|e| format!("cannot migrate call_history: {e}"))?;
        }
    }
    Ok(())
}

/// Log one call and prune beyond [`HISTORY_LIMIT`]. Returns the new row id.
/// `account_address` records which line placed/received the call; `None`
/// for legacy rows. `failure_class`/`failure_code`/`failure_reason` carry a
/// failed outgoing close (`CallFailure`); `None` otherwise and for legacy rows.
// One row carries every denormalized column, so the parameter count grows with
// the schema rather than behind a struct the two call sites must both build.
#[allow(clippy::too_many_arguments)]
pub fn log_call(
    conn: &Connection,
    peer: &str,
    direction: Direction,
    started_at: &str,
    duration_secs: Option<i64>,
    contact_name: Option<&str>,
    account_address: Option<&str>,
    failure_class: Option<&str>,
    failure_code: Option<u16>,
    failure_reason: Option<&str>,
) -> Result<i64, String> {
    conn.execute(
        "INSERT INTO call_history (peer, direction, started_at, duration_secs, contact_name, account_address,
          failure_class, failure_code, failure_reason)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)",
        params![
            peer,
            direction.as_str(),
            started_at,
            duration_secs,
            contact_name,
            account_address,
            failure_class,
            failure_code.map(i64::from),
            failure_reason,
        ],
    )
    .map_err(|e| format!("cannot log call: {e}"))?;
    let id = conn.last_insert_rowid();
    conn.execute(
        "DELETE FROM call_history WHERE id NOT IN
           (SELECT id FROM call_history ORDER BY started_at DESC, id DESC LIMIT ?1)",
        params![HISTORY_LIMIT as i64],
    )
    .map_err(|e| format!("cannot prune call_history: {e}"))?;
    Ok(id)
}

pub fn clear(conn: &Connection) -> Result<(), String> {
    conn.execute("DELETE FROM call_history", [])
        .map_err(|e| format!("cannot clear call_history: {e}"))?;
    Ok(())
}

/// Most recent calls, newest first.
pub fn recent_calls(conn: &Connection, limit: usize) -> Result<Vec<RecentCall>, String> {
    let mut stmt = conn
        .prepare(
            "SELECT id, peer, direction, started_at, duration_secs, contact_name, account_address,
               failure_class, failure_code, failure_reason
             FROM call_history ORDER BY started_at DESC, id DESC LIMIT ?1",
        )
        .map_err(|e| format!("cannot query call_history: {e}"))?;
    let rows = stmt
        .query_map(params![limit as i64], |row| {
            let dir: String = row.get(2)?;
            Ok(RecentCall {
                id: row.get(0)?,
                peer: row.get(1)?,
                direction: Direction::from_str(&dir).ok_or_else(|| {
                    rusqlite::Error::FromSqlConversionFailure(
                        2,
                        rusqlite::types::Type::Text,
                        format!("bad direction {dir:?}").into(),
                    )
                })?,
                started_at: row.get(3)?,
                duration_secs: row.get(4)?,
                contact_name: row.get(5)?,
                account_address: row.get(6)?,
                failure_class: row.get(7)?,
                failure_code: row.get::<_, Option<i64>>(8)?.map(|c| c as u16),
                failure_reason: row.get(9)?,
            })
        })
        .map_err(|e| format!("cannot read call_history: {e}"))?;
    rows.collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("cannot read call_history: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::db::Db;

    fn setup() -> Db {
        let db = Db::memory();
        create_table(&db.lock().unwrap()).unwrap();
        db
    }

    #[test]
    fn insert_and_ordering() {
        let db = setup();
        let conn = db.lock().unwrap();
        log_call(
            &conn,
            "sip:b@x",
            Direction::Incoming,
            "2026-01-01T10:00:00",
            Some(30),
            None,
            Some("sip:alice@sip.example.com"),
            None,
            None,
            None,
        )
        .unwrap();
        log_call(
            &conn,
            "sip:a@x",
            Direction::Outgoing,
            "2026-01-01T11:00:00",
            Some(5),
            Some("Al"),
            Some("sip:bob@sip.example.com"),
            None,
            None,
            None,
        )
        .unwrap();
        let recents = recent_calls(&conn, 10).unwrap();
        assert_eq!(recents.len(), 2);
        assert_eq!(recents[0].peer, "sip:a@x");
        assert_eq!(recents[0].contact_name.as_deref(), Some("Al"));
        assert_eq!(
            recents[0].account_address.as_deref(),
            Some("sip:bob@sip.example.com")
        );
        assert_eq!(recents[1].direction, Direction::Incoming);
        assert_eq!(
            recents[1].account_address.as_deref(),
            Some("sip:alice@sip.example.com")
        );
    }

    #[test]
    fn clear_removes_every_logged_call() {
        let db = setup();
        let conn = db.lock().unwrap();
        log_call(
            &conn,
            "sip:b@x",
            Direction::Incoming,
            "2026-01-01T10:00:00",
            Some(30),
            None,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        log_call(
            &conn,
            "sip:a@x",
            Direction::Outgoing,
            "2026-01-01T11:00:00",
            Some(5),
            None,
            None,
            None,
            None,
            None,
        )
        .unwrap();
        assert_eq!(recent_calls(&conn, 10).unwrap().len(), 2);
        clear(&conn).unwrap();
        assert!(recent_calls(&conn, 10).unwrap().is_empty());
    }

    #[test]
    fn prunes_beyond_limit() {
        let db = setup();
        let conn = db.lock().unwrap();
        for i in 0..(HISTORY_LIMIT + 5) {
            log_call(
                &conn,
                &format!("sip:{i}@x"),
                Direction::Outgoing,
                &format!("2026-01-01T10:{i:04}:00"),
                Some(1),
                None,
                None,
                None,
                None,
                None,
            )
            .unwrap();
        }
        let recents = recent_calls(&conn, HISTORY_LIMIT + 10).unwrap();
        assert_eq!(recents.len(), HISTORY_LIMIT);
        // Newest survives, oldest pruned.
        assert!(recents
            .iter()
            .any(|r| r.peer == format!("sip:{}@x", HISTORY_LIMIT + 4)));
        assert!(!recents.iter().any(|r| r.peer == "sip:0@x"));
    }

    /// A database created without `account_address` (legacy) migrates on
    /// open, and old rows remain readable with an unset address. Opening the
    /// migrated database a second time succeeds (no double ALTER).
    #[test]
    fn legacy_db_migrates_and_reopens() {
        let db = Db::memory();
        let conn = db.lock().unwrap();
        // Create the legacy schema (no account_address).
        conn.execute_batch(
            "CREATE TABLE call_history (
               id INTEGER PRIMARY KEY AUTOINCREMENT,
               peer TEXT NOT NULL,
               direction TEXT NOT NULL,
               started_at TEXT NOT NULL,
               duration_secs INTEGER,
               contact_name TEXT
             );",
        )
        .unwrap();
        // A legacy row.
        log_assume_legacy(&conn, "sip:old@x", "2026-01-01T09:00:00").unwrap();

        // Migration path.
        create_table(&conn).unwrap();
        let rows = recent_calls(&conn, 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].peer, "sip:old@x");
        assert_eq!(rows[0].account_address, None, "legacy row has no AOR");

        // Second open after migration must not error.
        create_table(&conn).unwrap();
        let rows2 = recent_calls(&conn, 10).unwrap();
        assert_eq!(rows2.len(), 1);

        // New rows record AOR.
        log_call(
            &conn,
            "sip:new@x",
            Direction::Outgoing,
            "2026-01-01T12:00:00",
            Some(2),
            None,
            Some("sip:line2@host"),
            None,
            None,
            None,
        )
        .unwrap();
        let rows3 = recent_calls(&conn, 10).unwrap();
        assert_eq!(rows3[0].account_address.as_deref(), Some("sip:line2@host"));
        assert_eq!(rows3[0].failure_class, None, "new row without failure");
        assert_eq!(rows3[1].failure_class, None, "legacy row has no class");
        assert_eq!(rows3[1].failure_code, None, "legacy row has no code");
    }

    /// Insert a row against the legacy table that lacks `account_address`.
    fn log_assume_legacy(conn: &Connection, peer: &str, started_at: &str) -> Result<i64, String> {
        conn.execute(
            "INSERT INTO call_history (peer, direction, started_at, duration_secs, contact_name)
             VALUES (?1, 'incoming', ?2, NULL, NULL)",
            params![peer, started_at],
        )
        .map_err(|e| format!("cannot insert legacy row: {e}"))?;
        Ok(conn.last_insert_rowid())
    }

    #[test]
    fn stores_failure_class_for_failed_outgoing_call() {
        let db = setup();
        let conn = db.lock().unwrap();
        log_call(
            &conn,
            "sip:b@x",
            Direction::Outgoing,
            "2026-01-01T10:00:00",
            Some(0),
            None,
            Some("sip:alice@sip.example.com"),
            Some("declined"),
            Some(603),
            Some("603 Decline"),
        )
        .unwrap();
        let rows = recent_calls(&conn, 10).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].failure_class.as_deref(), Some("declined"));
        assert_eq!(rows[0].failure_code, Some(603));
        assert_eq!(rows[0].failure_reason.as_deref(), Some("603 Decline"));
    }
}
