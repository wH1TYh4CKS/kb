//! Full-text search over section headings and bodies.
use crate::error::Result;
use crate::space;
use crate::store;
use rusqlite::Connection;
use std::path::Path;

pub struct Hit {
    pub space: String,
    pub doc: String,
    pub key: String,
    pub snippet: String,
    /// Lines of the section that contain a search word (what grep would show).
    pub lines: Vec<String>,
}

const MAX_LINES: usize = 3;
const MAX_LINE_CHARS: usize = 300;

/// Each word quoted, so punctuation never trips FTS5 syntax; `joiner` " " = AND, " OR " = OR.
pub fn fts_query(words: &[String], joiner: &str) -> String {
    words
        .iter()
        .flat_map(|w| w.split_whitespace())
        .map(|w| format!("\"{}\"", w.replace('"', "\"\"")))
        .collect::<Vec<_>>()
        .join(joiner)
}

/// Search one store; `public_only` limits hits to public docs.
pub fn in_store(
    conn: &Connection,
    space: &str,
    query: &str,
    terms: &[String],
    public_only: bool,
    limit: u32,
) -> Result<Vec<Hit>> {
    let mut stmt = conn.prepare(
        "SELECT f.doc_id, f.key, snippet(sections_fts, -1, '[', ']', '…', 12), f.heading || f.body
         FROM sections_fts f JOIN docs d ON d.id = f.doc_id
         WHERE sections_fts MATCH ?1 AND (?2 = 0 OR d.visibility = 'public')
         ORDER BY rank LIMIT ?3",
    )?;
    let rows = stmt.query_map(rusqlite::params![query, public_only, limit], |r| {
        Ok(Hit {
            space: space.to_string(),
            doc: r.get(0)?,
            key: r.get(1)?,
            snippet: one_line(&r.get::<_, String>(2)?),
            lines: matching_lines(&r.get::<_, String>(3)?, terms),
        })
    })?;
    Ok(rows.collect::<std::result::Result<_, _>>()?)
}

/// Own store in full, plus the public docs of every other space.
pub fn across(root: &Path, own: &str, query: &str, terms: &[String], limit: u32) -> Result<Vec<Hit>> {
    let mut hits = Vec::new();
    for name in space::with_store(root) {
        let conn = store::open_read(&space::db_path(root, &name))?;
        hits.extend(in_store(&conn, &name, query, terms, name != own, limit)?);
    }
    Ok(hits)
}

/// Search words, lowercased, for line matching.
pub fn terms(words: &[String]) -> Vec<String> {
    words.iter().flat_map(|w| w.split_whitespace()).map(str::to_lowercase).collect()
}

/// Up to MAX_LINES lines containing any term, best (most terms) first, in file order on ties.
fn matching_lines(text: &str, terms: &[String]) -> Vec<String> {
    let mut scored: Vec<(usize, usize, &str)> = text
        .lines()
        .enumerate()
        .map(|(i, l)| (terms.iter().filter(|t| l.to_lowercase().contains(t.as_str())).count(), i, l))
        .filter(|(n, _, l)| *n > 0 && !l.trim().is_empty())
        .collect();
    scored.sort_by(|a, b| b.0.cmp(&a.0).then(a.1.cmp(&b.1)));
    scored.into_iter().take(MAX_LINES).map(|(_, _, l)| clip(l.trim())).collect()
}

fn clip(line: &str) -> String {
    match line.char_indices().nth(MAX_LINE_CHARS) {
        Some((i, _)) => format!("{}…", &line[..i]),
        None => line.to_string(),
    }
}

fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}
