//! Append-only ledger: one line per finished step. Triggers in the schema block edits.
use crate::error::Result;
use crate::store;
use rusqlite::{Connection, params};

pub struct Entry {
    pub n: i64,
    pub at: String,
    pub who: String,
    pub what: String,
    pub result: String,
    pub proof: Option<String>,
}

pub fn add(conn: &Connection, who: &str, what: &str, result: &str, proof: Option<&str>) -> Result<i64> {
    let at = store::now(conn)?;
    conn.execute(
        "INSERT INTO ledger(at, who, what, result, proof) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![at, who, what, result, proof],
    )?;
    Ok(conn.last_insert_rowid())
}

/// Last `count` entries, oldest first.
pub fn tail(conn: &Connection, count: u32) -> Result<Vec<Entry>> {
    let mut stmt = conn.prepare(
        "SELECT n, at, who, what, result, proof FROM
           (SELECT * FROM ledger ORDER BY n DESC LIMIT ?1) ORDER BY n",
    )?;
    let rows = stmt.query_map([count], |r| {
        Ok(Entry { n: r.get(0)?, at: r.get(1)?, who: r.get(2)?, what: r.get(3)?, result: r.get(4)?, proof: r.get(5)? })
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}
