//! Which space a command acts on, and where each space's store lives.
use crate::error::{KbError, Result};
use std::path::{Path, PathBuf};

/// Spaces root: $KB_ROOT, else ~/spaces.
pub fn root() -> PathBuf {
    if let Some(r) = std::env::var_os("KB_ROOT") {
        return PathBuf::from(r);
    }
    let home = std::env::var_os("HOME").unwrap_or_default();
    PathBuf::from(home).join("spaces")
}

/// First path component under `root`, if `cwd` is inside it.
pub fn from_cwd(root: &Path, cwd: &Path) -> Option<String> {
    let rel = cwd.strip_prefix(root).ok()?;
    let first = rel.components().next()?;
    Some(first.as_os_str().to_string_lossy().into_owned())
}

/// --space flag wins, else the space the cwd sits in.
pub fn resolve(root: &Path, flag: Option<&str>) -> Result<String> {
    if let Some(s) = flag {
        return Ok(s.to_string());
    }
    let cwd = std::env::current_dir()?;
    from_cwd(root, &cwd).ok_or_else(|| {
        KbError::Bad(format!(
            "no space: cd into {}/<space> or pass --space <name>",
            root.display()
        ))
    })
}

pub fn db_path(root: &Path, space: &str) -> PathBuf {
    root.join(space).join("kb.db")
}

/// Every space that already has a store, sorted.
pub fn with_store(root: &Path) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(root) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter(|e| e.path().join("kb.db").is_file())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    names
}

/// Name of whoever is writing: $KB_WHO, else $USER.
pub fn who() -> String {
    std::env::var("KB_WHO")
        .or_else(|_| std::env::var("USER"))
        .unwrap_or_else(|_| "unknown".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cwd_inside_space() {
        let r = Path::new("/h/spaces");
        assert_eq!(from_cwd(r, Path::new("/h/spaces/biz/plan")).as_deref(), Some("biz"));
        assert_eq!(from_cwd(r, Path::new("/h/spaces")), None);
        assert_eq!(from_cwd(r, Path::new("/tmp")), None);
    }
}
