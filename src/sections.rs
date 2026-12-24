//! Docs and their sections: read one piece, replace one piece, replace a whole doc.
use crate::error::{KbError, Result};
use crate::store;
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

pub struct Doc {
    pub id: String,
    pub title: String,
    pub kind: String,
    pub visibility: String,
    pub updated_at: String,
}

pub struct Section {
    pub key: String,
    pub heading: String,
    pub body: String,
    pub updated_at: String,
}

/// A section as it arrives from import, before it gets timestamps.
pub struct NewSection {
    pub key: String,
    pub heading: String,
    pub body: String,
}

pub fn doc(conn: &Connection, id: &str) -> Result<Option<Doc>> {
    Ok(conn
        .query_row(
            "SELECT id, title, kind, visibility, updated_at FROM docs WHERE id = ?1",
            [id],
            row_to_doc,
        )
        .optional()?)
}

pub fn docs(conn: &Connection) -> Result<Vec<Doc>> {
    let mut stmt = conn.prepare("SELECT id, title, kind, visibility, updated_at FROM docs ORDER BY id")?;
    let rows = stmt.query_map([], row_to_doc)?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

fn row_to_doc(r: &rusqlite::Row) -> rusqlite::Result<Doc> {
    Ok(Doc { id: r.get(0)?, title: r.get(1)?, kind: r.get(2)?, visibility: r.get(3)?, updated_at: r.get(4)? })
}

pub fn get(conn: &Connection, doc_id: &str, key: &str) -> Result<Option<Section>> {
    Ok(conn
        .query_row(
            "SELECT key, heading, body, updated_at FROM sections WHERE doc_id = ?1 AND key = ?2",
            [doc_id, key],
            row_to_section,
        )
        .optional()?)
}

/// All sections of a doc in reading order.
pub fn list(conn: &Connection, doc_id: &str) -> Result<Vec<Section>> {
    let mut stmt =
        conn.prepare("SELECT key, heading, body, updated_at FROM sections WHERE doc_id = ?1 ORDER BY ord")?;
    let rows = stmt.query_map([doc_id], row_to_section)?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

fn row_to_section(r: &rusqlite::Row) -> rusqlite::Result<Section> {
    Ok(Section { key: r.get(0)?, heading: r.get(1)?, body: r.get(2)?, updated_at: r.get(3)? })
}

/// Replace one section's body. `if_updated` = the updated_at the caller last saw;
/// a mismatch means someone else wrote in between, so nothing is written.
pub fn put(
    conn: &mut Connection,
    doc_id: &str,
    key: &str,
    body: &str,
    heading: Option<&str>,
    if_updated: Option<&str>,
    who: &str,
) -> Result<String> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let current = get(&tx, doc_id, key)?;
    refuse_if_stale(current.as_ref(), if_updated)?;
    let now = store::now(&tx)?;
    ensure_doc(&tx, doc_id, &now, who)?;
    let explicit_heading = heading.is_some();
    let heading = match (heading, &current) {
        (Some(h), _) => line(h),
        (None, Some(c)) => c.heading.clone(),
        (None, None) => format!("## {key}\n"),
    };
    // `kb get` prints the heading first; a body that starts with the stored heading is that output.
    let body = match &current {
        Some(c) if !explicit_heading && !c.heading.is_empty() => body.strip_prefix(c.heading.as_str()).unwrap_or(body),
        _ => body,
    };
    let body = line(body);
    write_section(&tx, doc_id, key, &heading, &body, &now, who)?;
    touch_doc(&tx, doc_id, &now, who)?;
    tx.commit()?;
    Ok(now)
}

fn refuse_if_stale(current: Option<&Section>, if_updated: Option<&str>) -> Result<()> {
    let Some(expected) = if_updated else { return Ok(()) };
    let actual = current.map(|c| c.updated_at.as_str()).unwrap_or("(missing)");
    if actual == expected {
        return Ok(());
    }
    Err(KbError::Stale { current: actual.to_string() })
}

/// Text ends with exactly one trailing newline when non-empty, so exports concatenate cleanly.
fn line(text: &str) -> String {
    if text.is_empty() || text.ends_with('\n') {
        return text.to_string();
    }
    format!("{text}\n")
}

fn ensure_doc(tx: &Transaction, doc_id: &str, now: &str, who: &str) -> Result<()> {
    tx.execute(
        "INSERT OR IGNORE INTO docs(id, title, kind, visibility, updated_at, updated_by)
         VALUES (?1, ?1, 'note', 'private', ?2, ?3)",
        params![doc_id, now, who],
    )?;
    Ok(())
}

fn touch_doc(tx: &Transaction, doc_id: &str, now: &str, who: &str) -> Result<()> {
    tx.execute("UPDATE docs SET updated_at = ?2, updated_by = ?3 WHERE id = ?1", params![doc_id, now, who])?;
    Ok(())
}

fn write_section(
    tx: &Transaction,
    doc_id: &str,
    key: &str,
    heading: &str,
    body: &str,
    now: &str,
    who: &str,
) -> Result<()> {
    tx.execute(
        "INSERT INTO sections(doc_id, key, ord, heading, body, updated_at, updated_by)
         VALUES (?1, ?2, (SELECT COALESCE(MAX(ord), -1) + 1 FROM sections WHERE doc_id = ?1), ?3, ?4, ?5, ?6)
         ON CONFLICT(doc_id, key) DO UPDATE SET heading = ?3, body = ?4, updated_at = ?5, updated_by = ?6",
        params![doc_id, key, heading, body, now, who],
    )?;
    index_section(tx, doc_id, key, heading, body)
}

fn index_section(tx: &Transaction, doc_id: &str, key: &str, heading: &str, body: &str) -> Result<()> {
    tx.execute("DELETE FROM sections_fts WHERE doc_id = ?1 AND key = ?2", [doc_id, key])?;
    tx.execute(
        "INSERT INTO sections_fts(doc_id, key, heading, body) VALUES (?1, ?2, ?3, ?4)",
        [doc_id, key, heading, body],
    )?;
    Ok(())
}

/// Replace a whole doc (import): metadata plus every section, in one transaction.
pub fn replace_doc(conn: &mut Connection, meta: &Doc, parts: &[NewSection], who: &str) -> Result<String> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let now = store::now(&tx)?;
    clear_doc(&tx, &meta.id)?;
    tx.execute(
        "INSERT INTO docs(id, title, kind, visibility, updated_at, updated_by) VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
        params![meta.id, meta.title, meta.kind, meta.visibility, now, who],
    )?;
    for p in parts {
        write_section(&tx, &meta.id, &p.key, &p.heading, &p.body, &now, who)?;
    }
    tx.commit()?;
    Ok(now)
}

/// Drop a doc and its sections (the ledger is never touched). False if it did not exist.
pub fn remove_doc(conn: &mut Connection, doc_id: &str) -> Result<bool> {
    let tx = conn.transaction_with_behavior(TransactionBehavior::Immediate)?;
    let existed = doc(&tx, doc_id)?.is_some();
    clear_doc(&tx, doc_id)?;
    tx.commit()?;
    Ok(existed)
}

fn clear_doc(tx: &Transaction, doc_id: &str) -> Result<()> {
    tx.execute("DELETE FROM sections_fts WHERE doc_id = ?1", [doc_id])?;
    tx.execute("DELETE FROM sections WHERE doc_id = ?1", [doc_id])?;
    tx.execute("DELETE FROM docs WHERE id = ?1", [doc_id])?;
    Ok(())
}

/// The doc back as one markdown text, byte for byte as imported.
pub fn to_markdown(parts: &[Section]) -> String {
    parts.iter().map(|s| format!("{}{}", s.heading, s.body)).collect()
}
