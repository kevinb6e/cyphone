//! SQLite connection setup for history + contacts (v2).
//!
//! One file, `softphone.db`, lives next to `account.json` in the app config
//! dir. WAL mode + foreign keys, same as every other Tauri app.

use std::path::Path;

use rusqlite::Connection;

/// Append the DB file name to the config dir.
pub fn db_file(dir: &Path) -> std::path::PathBuf {
    dir.join("softphone.db")
}

/// Open (creating dirs + file as needed) and pragma the connection.
pub fn open(dir: &Path) -> Result<Connection, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("cannot create config dir: {e}"))?;
    let conn = Connection::open(db_file(dir)).map_err(|e| format!("cannot open db: {e}"))?;
    conn.pragma_update(None, "journal_mode", "WAL")
        .map_err(|e| format!("cannot set WAL mode: {e}"))?;
    conn.pragma_update(None, "foreign_keys", "ON")
        .map_err(|e| format!("cannot enable foreign keys: {e}"))?;
    Ok(conn)
}

/// Shared handle: the `Phone` owner thread is the only reader, so the
/// `Mutex` guards re-entry rather than concurrency. `Send` so it can live
/// in `Phone`.
pub struct Db {
    conn: std::sync::Mutex<Connection>,
}

impl Db {
    pub fn open(dir: &Path) -> Result<Self, String> {
        Ok(Self {
            conn: std::sync::Mutex::new(open(dir)?),
        })
    }

    /// In-memory DB for unit + integration tests (private tables per test
    /// via `:memory:`). Test builds only — gated out of shipped binaries so
    /// its expects can never fire in production.
    #[cfg(any(test, feature = "test-support"))]
    #[doc(hidden)]
    pub fn memory() -> Self {
        let conn = Connection::open_in_memory().expect("memory db");
        conn.pragma_update(None, "foreign_keys", "ON")
            .expect("fk pragma");
        Self {
            conn: std::sync::Mutex::new(conn),
        }
    }

    pub fn lock(&self) -> Result<std::sync::MutexGuard<'_, Connection>, String> {
        self.conn
            .lock()
            .map_err(|e| format!("db lock poisoned: {e}"))
    }
}
