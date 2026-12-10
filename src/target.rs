//! Parsing what a command points at: `[space:]doc[#section]` or `kb://space/doc#section`.
use crate::error::{KbError, Result};

#[derive(Debug, PartialEq)]
pub struct Target {
    pub space: Option<String>,
    pub doc: String,
    pub key: Option<String>,
}

pub fn parse(text: &str) -> Result<Target> {
    let (space, rest) = split_space(text);
    let (doc, key) = match rest.split_once('#') {
        Some((d, k)) => (d, Some(k.to_string())),
        None => (rest, None),
    };
    if doc.is_empty() || key.as_deref() == Some("") {
        return Err(KbError::Bad(format!("bad target '{text}': want [space:]doc[#section] or kb://space/doc#section")));
    }
    validate_doc_id(doc)?;
    Ok(Target { space, doc: doc.to_string(), key })
}

/// A doc id is a relative path inside the space: no `..` segment, no leading `/`, no backslash, no `:`.
pub fn validate_doc_id(doc: &str) -> Result<()> {
    let escapes = doc.starts_with('/') || doc.contains(['\\', ':']) || doc.split('/').any(|seg| seg == "..");
    if escapes {
        return Err(KbError::Bad(format!("bad doc id '{doc}': must be a relative path with no '..', leading '/', '\\' or ':'")));
    }
    Ok(())
}

fn split_space(text: &str) -> (Option<String>, &str) {
    if let Some(uri) = text.strip_prefix("kb://") {
        return match uri.split_once('/') {
            Some((s, rest)) => (Some(s.to_string()), rest),
            None => (None, uri),
        };
    }
    match text.split_once(':') {
        Some((s, rest)) => (Some(s.to_string()), rest),
        None => (None, text),
    }
}

impl Target {
    pub fn uri(&self, space: &str) -> String {
        let sec = self.key.as_ref().map(|k| format!("#{k}")).unwrap_or_default();
        format!("kb://{}/{}{sec}", self.space.as_deref().unwrap_or(space), self.doc)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms() {
        let t = parse("kb://biz/reports/x#now").unwrap();
        assert_eq!((t.space.as_deref(), t.doc.as_str(), t.key.as_deref()), (Some("biz"), "reports/x", Some("now")));
        let t = parse("research:progress").unwrap();
        assert_eq!((t.space.as_deref(), t.key), (Some("research"), None));
        assert_eq!(parse("plan#a").unwrap().space, None);
        assert!(parse("#a").is_err());
    }

    #[test]
    fn parent_segments_are_refused() {
        assert!(parse("../etc/passwd").is_err());
        assert!(parse("reports/../../x").is_err());
        assert!(parse("kb://biz/a/..").is_err());
        assert!(parse("a..b").is_ok());
    }

    #[test]
    fn absolute_and_backslash_ids_are_refused() {
        assert!(parse("kb://biz//etc/passwd").is_err());
        assert!(parse("biz:/etc/passwd").is_err());
        assert!(parse("a\\b").is_err());
        assert!(validate_doc_id("/abs").is_err());
    }

    #[test]
    fn colon_in_doc_id_is_refused() {
        assert!(parse("kb://biz/a:b").is_err());
        assert!(validate_doc_id("a:b").is_err());
        assert!(validate_doc_id("reports/x").is_ok());
    }
}
