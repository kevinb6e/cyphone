//! Local contact book (contacts spec, v2): name + number + favorite.
//!
//! Caller-ID resolution is an exact match on the stored number; SIP URIs
//! match on the full string or the bare user part.

use rusqlite::{params, Connection};

/// One contact row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Contact {
    pub id: i64,
    pub name: String,
    pub number: String,
    pub favorite: bool,
}

/// The SIP URI a contact's number stands for, if it is one (presence-mwi
/// spec). A bare phone number has no host to send a SUBSCRIBE to, so it is
/// not a SIP address and stays unwatched; `user@host` is the dialer's
/// spelling of the same URI.
pub fn sip_uri(number: &str) -> Option<String> {
    let n = number.trim();
    if n.is_empty() {
        return None;
    }
    let lower = n.to_ascii_lowercase();
    if lower.starts_with("sip:") || lower.starts_with("sips:") {
        return Some(n.to_string());
    }
    if n.contains('@') && !n.contains(char::is_whitespace) {
        return Some(format!("sip:{n}"));
    }
    None
}

/// Create the table if absent. Idempotent — safe to run on every open.
pub fn create_table(conn: &Connection) -> Result<(), String> {
    conn.execute_batch(
        "CREATE TABLE IF NOT EXISTS contacts (
           id INTEGER PRIMARY KEY AUTOINCREMENT,
           name TEXT NOT NULL,
           number TEXT NOT NULL,
           favorite INTEGER NOT NULL DEFAULT 0,
           created_at TEXT NOT NULL DEFAULT (datetime('now'))
         );
         CREATE INDEX IF NOT EXISTS idx_contacts_name ON contacts(name COLLATE NOCASE);",
    )
    .map_err(|e| format!("cannot create contacts table: {e}"))
}

/// All contacts, favorites first then alphabetical.
pub fn list(conn: &Connection) -> Result<Vec<Contact>, String> {
    let mut stmt = conn
        .prepare("SELECT id, name, number, favorite FROM contacts ORDER BY favorite DESC, name COLLATE NOCASE")
        .map_err(|e| format!("cannot query contacts: {e}"))?;
    let rows: Vec<Contact> = stmt
        .query_map([], row_to_contact)
        .map_err(|e| format!("cannot read contacts: {e}"))?
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| format!("cannot read contacts: {e}"))?;
    Ok(rows)
}

pub fn add(conn: &Connection, name: &str, number: &str, favorite: bool) -> Result<Contact, String> {
    let name = name.trim();
    let number = number.trim();
    if name.is_empty() {
        return Err("contact name is required".into());
    }
    if number.is_empty() {
        return Err("contact number is required".into());
    }
    conn.execute(
        "INSERT INTO contacts (name, number, favorite) VALUES (?1, ?2, ?3)",
        params![name, number, i64::from(favorite)],
    )
    .map_err(|e| format!("cannot add contact: {e}"))?;
    Ok(Contact {
        id: conn.last_insert_rowid(),
        name: name.into(),
        number: number.into(),
        favorite,
    })
}

pub fn update(
    conn: &Connection,
    id: i64,
    name: &str,
    number: &str,
    favorite: bool,
) -> Result<(), String> {
    let n = conn
        .execute(
            "UPDATE contacts SET name = ?1, number = ?2, favorite = ?3 WHERE id = ?4",
            params![name.trim(), number.trim(), i64::from(favorite), id],
        )
        .map_err(|e| format!("cannot update contact: {e}"))?;
    if n == 0 {
        return Err("contact not found".into());
    }
    Ok(())
}

pub fn delete(conn: &Connection, id: i64) -> Result<(), String> {
    let n = conn
        .execute("DELETE FROM contacts WHERE id = ?1", params![id])
        .map_err(|e| format!("cannot delete contact: {e}"))?;
    if n == 0 {
        return Err("contact not found".into());
    }
    Ok(())
}

/// Exact match on number, else match on the SIP user part (`sip:al@x` → `al`).
pub fn find_by_number(conn: &Connection, number: &str) -> Result<Option<Contact>, String> {
    let mut stmt = conn
        .prepare("SELECT id, name, number, favorite FROM contacts WHERE number = ?1 LIMIT 1")
        .map_err(|e| format!("cannot query contacts: {e}"))?;
    let mut rows = stmt
        .query_map(params![number], row_to_contact)
        .map_err(|e| format!("cannot read contacts: {e}"))?;
    if let Some(row) = rows.next() {
        return row
            .map(Some)
            .map_err(|e| format!("cannot read contacts: {e}"));
    }
    let bare = match number.get(..4) {
        Some(prefix) if prefix.eq_ignore_ascii_case("sip:") => &number[4..],
        _ => number,
    };
    let user = bare.split('@').next().unwrap_or(bare);
    if user == number {
        return Ok(None);
    }
    let mut stmt = conn
        .prepare("SELECT id, name, number, favorite FROM contacts WHERE number = ?1 LIMIT 1")
        .map_err(|e| format!("cannot query contacts: {e}"))?;
    let mut rows = stmt
        .query_map(params![user], row_to_contact)
        .map_err(|e| format!("cannot read contacts: {e}"))?;
    match rows.next() {
        Some(row) => row
            .map(Some)
            .map_err(|e| format!("cannot read contacts: {e}")),
        None => Ok(None),
    }
}

fn row_to_contact(row: &rusqlite::Row<'_>) -> rusqlite::Result<Contact> {
    Ok(Contact {
        id: row.get(0)?,
        name: row.get(1)?,
        number: row.get(2)?,
        favorite: row.get::<_, i64>(3)? != 0,
    })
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
    fn crud_round_trip() {
        let db = setup();
        let conn = db.lock().unwrap();
        let c = add(&conn, "Alice", "sip:alice@example.com", true).unwrap();
        assert_eq!(list(&conn).unwrap().len(), 1);
        update(&conn, c.id, "Alice A", "sip:alice@example.com", false).unwrap();
        assert_eq!(list(&conn).unwrap()[0].name, "Alice A");
        delete(&conn, c.id).unwrap();
        assert!(list(&conn).unwrap().is_empty());
        assert!(delete(&conn, c.id).is_err());
    }

    #[test]
    fn find_by_number_exact_and_user_part() {
        let db = setup();
        let conn = db.lock().unwrap();
        add(&conn, "Alice", "sip:alice@example.com", false).unwrap();
        add(&conn, "Bob", "1234", false).unwrap();
        assert_eq!(
            find_by_number(&conn, "sip:alice@example.com")
                .unwrap()
                .unwrap()
                .name,
            "Alice"
        );
        // Bare user part also resolves.
        assert_eq!(
            find_by_number(&conn, "sip:1234@server")
                .unwrap()
                .unwrap()
                .name,
            "Bob"
        );
        assert!(find_by_number(&conn, "sip:nobody@x").unwrap().is_none());
    }

    /// Only a SIP address can carry a presence subscription.
    #[test]
    fn only_sip_addresses_are_watchable() {
        assert_eq!(
            sip_uri("sip:alice@example.com").as_deref(),
            Some("sip:alice@example.com")
        );
        assert_eq!(
            sip_uri("SIPS:alice@example.com").as_deref(),
            Some("SIPS:alice@example.com")
        );
        assert_eq!(
            sip_uri("alice@example.com").as_deref(),
            Some("sip:alice@example.com")
        );
        // A phone number has no host: no subscription, no status to show.
        assert_eq!(sip_uri("1234"), None);
        assert_eq!(sip_uri("+33 1 23 45 67 89"), None);
        assert_eq!(sip_uri(""), None);
    }
}
