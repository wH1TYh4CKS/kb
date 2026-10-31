//! Opening a space store: connection settings and schema.
use crate::error::{KbError, Result};
use rusqlite::{Connection, OpenFlags};
use std::path::Path;
use std::time::Duration;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS docs(
  id TEXT PRIMARY KEY,
  title TEXT NOT NULL,
  kind TEXT NOT NULL,
  visibility TEXT NOT NULL CHECK(visibility IN ('private','public')),
  updated_at TEXT NOT NULL,
  updated_by TEXT NOT NULL);
CREATE TABLE IF NOT EXISTS sections(
  doc_id TEXT NOT NULL,
  key TEXT NOT NULL,
  ord INTEGER NOT NULL,
  heading TEXT NOT NULL,
  body TEXT NOT NULL,
  updated_at TEXT NOT NULL,
  updated_by TEXT NOT NULL,
  PRIMARY KEY(doc_id, key));
CREATE TABLE IF NOT EXISTS ledger(
  n INTEGER PRIMARY KEY,
  at TEXT NOT NULL,
  who TEXT NOT NULL,
  what TEXT NOT NULL,
  result TEXT NOT NULL,
  proof TEXT);
CREATE TRIGGER IF NOT EXISTS ledger_no_update BEFORE UPDATE ON ledger
  BEGIN SELECT RAISE(ABORT, 'ledger is append-only'); END;
CREATE TRIGGER IF NOT EXISTS ledger_no_delete BEFORE DELETE ON ledger
  BEGIN SELECT RAISE(ABORT, 'ledger is append-only'); END;
CREATE VIRTUAL TABLE IF NOT EXISTS sections_fts
  USING fts5(doc_id UNINDEXED, key UNINDEXED, heading, body);
";

/// Read-write store for `path`; creates the file and schema when missing.
pub fn open(path: &Path) -> Result<Connection> {
    let parent = path.parent().unwrap_or(Path::new("."));
    if !parent.is_dir() {
        return Err(KbError::NotFound(format!("space dir {}", parent.display())));
    }
    let conn = Connection::open(path)?;
    configure(&conn)?;
    conn.execute_batch(SCHEMA)?;
    Ok(conn)
}

/// Read-only store for another space; never creates anything.
pub fn open_read(path: &Path) -> Result<Connection> {
    if !path.is_file() {
        return Err(KbError::NotFound(format!("store {}", path.display())));
    }
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY)?;
    conn.busy_timeout(Duration::from_secs(5))?;
    Ok(conn)
}

fn configure(conn: &Connection) -> Result<()> {
    conn.busy_timeout(Duration::from_secs(5))?;
    conn.pragma_update(None, "journal_mode", "WAL")?;
    conn.pragma_update(None, "synchronous", "NORMAL")?;
    Ok(())
}

/// ISO-8601 UTC with milliseconds, from SQLite's clock.
pub fn now(conn: &Connection) -> Result<String> {
    Ok(conn.query_row("SELECT strftime('%Y-%m-%dT%H:%M:%fZ','now')", [], |r| r.get(0))?)
}
