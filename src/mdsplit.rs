//! Split markdown into sections at top-level headings, keeping every byte.
use crate::sections::NewSection;
use pulldown_cmark::{Event, HeadingLevel, Options, Parser, Tag, TagEnd};
use std::collections::{HashMap, HashSet};
use std::ops::Range;

/// Key of the text before the first heading.
pub const TOP_KEY: &str = "_top";

pub fn options() -> Options {
    Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH | Options::ENABLE_TASKLISTS
}

/// A heading that starts a section: where it sits and its plain text.
struct Cut {
    range: Range<usize>,
    text: String,
}

/// Sections whose heading+body concatenate back to `text` exactly.
pub fn split(text: &str, max_level: u8) -> Vec<NewSection> {
    let cuts = find_cuts(text, max_level);
    let mut keys = KeyMaker::default();
    let mut out = Vec::new();
    let first = cuts.first().map_or(text.len(), |c| c.range.start);
    if first > 0 {
        out.push(NewSection { key: TOP_KEY.into(), heading: String::new(), body: text[..first].into() });
    }
    for (i, cut) in cuts.iter().enumerate() {
        let head_end = line_end(text, cut.range.end);
        let next = cuts.get(i + 1).map_or(text.len(), |c| c.range.start);
        out.push(NewSection {
            key: keys.make(&cut.text),
            heading: text[cut.range.start..head_end].into(),
            body: text[head_end..next].into(),
        });
    }
    out
}

/// Split each section's body further at entry starts (top-level `- ` bullets or
/// lines starting with a date) for flat files like LESSONS/LEDGER. Bytes kept.
pub fn split_entries(parts: Vec<NewSection>) -> Vec<NewSection> {
    let mut keys = KeyMaker::default();
    let mut out = Vec::new();
    for p in parts {
        let cuts = entry_cuts(&p.body);
        let head_end = cuts.first().copied().unwrap_or(p.body.len());
        out.push(NewSection { key: keys.make_exact(&p.key), heading: p.heading, body: p.body[..head_end].into() });
        for (i, &start) in cuts.iter().enumerate() {
            let end = cuts.get(i + 1).copied().unwrap_or(p.body.len());
            let entry = &p.body[start..end];
            out.push(NewSection { key: keys.make(&entry_label(entry)), heading: String::new(), body: entry.into() });
        }
    }
    out
}

/// Byte offsets of lines that start an entry, outside fenced code.
fn entry_cuts(body: &str) -> Vec<usize> {
    let mut cuts = Vec::new();
    let mut in_fence = false;
    let mut offset = 0;
    for line in body.split_inclusive('\n') {
        if line.starts_with("```") || line.starts_with("~~~") {
            in_fence = !in_fence;
        } else if !in_fence && is_entry_start(line) {
            cuts.push(offset);
        }
        offset += line.len();
    }
    cuts
}

fn is_entry_start(line: &str) -> bool {
    line.starts_with("- ") || line.starts_with("* ") || starts_with_date(line)
}

/// YYYY-MM-DD at the very start of the line.
fn starts_with_date(line: &str) -> bool {
    let b = line.as_bytes();
    b.len() >= 10
        && b[..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit)
}

/// First 8 words of the entry's first line, bullet marker dropped.
fn entry_label(entry: &str) -> String {
    let first = entry.lines().next().unwrap_or("");
    let first = first.trim_start_matches(['-', '*', ' ']);
    first.split_whitespace().take(8).collect::<Vec<_>>().join(" ")
}

/// Headings at level <= max_level that begin a line (not inside lists or quotes).
fn find_cuts(text: &str, max_level: u8) -> Vec<Cut> {
    let mut cuts = Vec::new();
    let mut open: Option<Cut> = None;
    for (event, range) in Parser::new_ext(text, options()).into_offset_iter() {
        match event {
            Event::Start(Tag::Heading { level, .. }) if is_cut(text, &range, level, max_level) => {
                open = Some(Cut { range, text: String::new() });
            }
            Event::Text(t) | Event::Code(t) => {
                if let Some(c) = open.as_mut() {
                    c.text.push_str(&t);
                }
            }
            Event::End(TagEnd::Heading(_)) => cuts.extend(open.take()),
            _ => {}
        }
    }
    cuts
}

fn is_cut(text: &str, range: &Range<usize>, level: HeadingLevel, max_level: u8) -> bool {
    let at_line_start = range.start == 0 || text.as_bytes()[range.start - 1] == b'\n';
    at_line_start && (level as u8) <= max_level
}

/// Index just past the newline that ends the heading (or end of text).
fn line_end(text: &str, from: usize) -> usize {
    if from > 0 && text.as_bytes()[from - 1] == b'\n' {
        return from;
    }
    text[from..].find('\n').map_or(text.len(), |i| from + i + 1)
}

/// Section keys: slug of the heading, made unique within the doc.
#[derive(Default)]
pub struct KeyMaker {
    seen: HashMap<String, u32>,
    used: HashSet<String>,
}

impl KeyMaker {
    pub fn make(&mut self, heading: &str) -> String {
        self.make_exact(&slug(heading))
    }

    /// Like `make`, for a key that is already a slug.
    pub fn make_exact(&mut self, key: &str) -> String {
        let base = key.to_string();
        loop {
            let n = self.seen.entry(base.clone()).or_insert(0);
            *n += 1;
            let candidate = if *n == 1 { base.clone() } else { format!("{base}-{n}") };
            if self.used.insert(candidate.clone()) {
                return candidate;
            }
        }
    }
}

/// lowercase, letters/digits kept, everything else collapsed to '-'.
pub fn slug(text: &str) -> String {
    let mut out = String::new();
    for ch in text.chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() {
            out.push(ch);
        } else if !out.is_empty() && !out.ends_with('-') {
            out.push('-');
        }
    }
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() { "section".into() } else { trimmed.into() }
}

/// Plain text of the first level-1 heading, if any.
pub fn title(text: &str) -> Option<String> {
    split(text, 1).into_iter().find(|s| s.key != TOP_KEY).map(|s| {
        s.heading.trim_start_matches('#').trim().to_string()
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn join(parts: &[NewSection]) -> String {
        parts.iter().map(|p| format!("{}{}", p.heading, p.body)).collect()
    }

    #[test]
    fn round_trip_exact() {
        let md = "intro\n\n# Title\ntext\n\n## Now\n- a\n\n```sh\n# not a heading\n```\n### deep\nx\n## Now\ny";
        let parts = split(md, 2);
        assert_eq!(join(&parts), md);
        let keys: Vec<_> = parts.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, ["_top", "title", "now", "now-2"]);
    }

    #[test]
    fn nested_headings_stay_in_body() {
        let md = "# A\n> ## quoted\n- ## listed\n";
        assert_eq!(split(md, 2).len(), 1);
    }

    #[test]
    fn entries_round_trip() {
        let md = "# x lessons\n(intro)\n- 2026-10-03 · first lesson\n  more\n- second\n```\n- not entry\n```\n2026-10-04 · ledger line\n";
        let parts = split_entries(split(md, 2));
        assert_eq!(join(&parts), md);
        let keys: Vec<_> = parts.iter().map(|p| p.key.as_str()).collect();
        assert_eq!(keys, ["x-lessons", "2026-10-03-first-lesson", "second", "2026-10-04-ledger-line"]);
    }

    fn keys_of(md: &str) -> Vec<String> {
        split(md, 2).into_iter().map(|p| p.key).collect()
    }

    #[test]
    fn duplicate_slug_then_literal_suffix_stays_unique() {
        let keys = keys_of("## a\n1\n## a\n2\n## a 2\n3\n");
        assert_eq!(keys, ["a", "a-2", "a-2-2"]);
    }

    #[test]
    fn literal_suffix_before_duplicates_stays_unique() {
        let keys = keys_of("## a 2\n1\n## a\n2\n## a\n3\n");
        let mut sorted = keys.clone();
        sorted.sort();
        sorted.dedup();
        assert_eq!(sorted.len(), 3, "keys collided: {keys:?}");
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("RESUME HERE (2026-10-29 late)"), "resume-here-2026-10-29-late");
        assert_eq!(slug("!!!"), "section");
    }
}
