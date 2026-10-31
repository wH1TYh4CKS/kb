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
    Ok(Target { space, doc: doc.to_string(), key })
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
}
