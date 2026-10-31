//! Space isolation: own store read-write; other spaces read-only and public docs only.
use crate::error::{KbError, Result};
use crate::sections::{self, Doc};
use crate::space;
use crate::store;
use rusqlite::Connection;
use std::path::Path;

/// Context every command runs in.
pub struct Ctx {
    pub root: std::path::PathBuf,
    pub own: String,
}

impl Ctx {
    pub fn own_store(&self) -> Result<Connection> {
        store::open(&space::db_path(&self.root, &self.own))
    }

    /// Store holding `space`'s docs, opened for reading.
    pub fn read_store(&self, space: &str) -> Result<Connection> {
        if space == self.own {
            return self.own_store();
        }
        store::open_read(&space::db_path(&self.root, space))
    }

    /// Doc metadata, refused when it is another space's private doc.
    pub fn readable_doc(&self, conn: &Connection, space: &str, doc_id: &str) -> Result<Doc> {
        let doc = sections::doc(conn, doc_id)?.ok_or_else(|| KbError::NotFound(format!("doc {space}:{doc_id}")))?;
        refuse_private(&self.own, space, &doc)?;
        Ok(doc)
    }
}

fn refuse_private(own: &str, space: &str, doc: &Doc) -> Result<()> {
    if space == own || doc.visibility == "public" {
        return Ok(());
    }
    Err(KbError::Denied(format!("{space}:{} is private to space {space}", doc.id)))
}

/// Writes only ever go to the caller's own space.
pub fn refuse_foreign_write(own: &str, space: Option<&str>) -> Result<()> {
    match space {
        Some(s) if s != own => Err(KbError::Denied(format!("space {own} cannot write to space {s}"))),
        _ => Ok(()),
    }
}

/// Doc id for an imported file: path relative to the space dir, no .md, lowercase.
pub fn doc_id_for(space_dir: &Path, file: &Path) -> String {
    let rel = file.strip_prefix(space_dir).unwrap_or(file);
    let rel = rel.with_extension("");
    rel.to_string_lossy().to_lowercase().replace('\\', "/")
}

/// Kind from the file name: progress | plan | report | lessons | tools | ledger | note.
pub fn kind_for(doc_id: &str) -> &'static str {
    let name = doc_id.rsplit('/').next().unwrap_or(doc_id);
    match name {
        "progress" => "progress",
        "lessons" => "lessons",
        "tools" => "tools",
        "ledger" => "ledger",
        _ if doc_id.starts_with("reports/") || doc_id.starts_with("results/") => "report",
        _ if doc_id.starts_with("plans/") || doc_id.contains("plan") => "plan",
        _ => "note",
    }
}

/// Public = the paths every space may already read today.
pub fn public_by_path(doc_id: &str) -> bool {
    ["reports/", "results/", "newsletter/issues/"].iter().any(|p| doc_id.starts_with(p))
        || doc_id == "layout"
        || (doc_id.starts_with("jobs/") && doc_id.contains("/check/"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_and_kinds() {
        let id = doc_id_for(Path::new("/s/biz"), Path::new("/s/biz/reports/2026-10-29-X.md"));
        assert_eq!(id, "reports/2026-10-29-x");
        assert_eq!(kind_for(&id), "report");
        assert!(public_by_path(&id));
        assert_eq!(kind_for("progress"), "progress");
        assert!(!public_by_path("progress"));
    }
}
