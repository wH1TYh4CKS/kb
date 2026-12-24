//! One self-contained HTML page for people: inline CSS, no external loads, light/dark.
use crate::mdsplit;
use crate::sections::Section;
use pulldown_cmark::{CowStr, Event, LinkType, Parser, Tag, TagEnd, html};
use std::collections::HashMap;

const CSS: &str = r#"
:root{--bg:#fbfaf7;--fg:#1d1d1b;--mute:#6b6a65;--line:#d9d6cf;--acc:#1f5fa8;--code:#f0eee8}
@media (prefers-color-scheme:dark){:root{--bg:#141413;--fg:#e9e7e1;--mute:#9a988f;--line:#34332f;--acc:#7fb0ea;--code:#1f1f1d}}
*{border-radius:0}
body{background:var(--bg);color:var(--fg);font:17px/1.6 Ubuntu,system-ui,sans-serif;margin:0}
main{max-width:980px;margin:0 auto;padding:32px 16px 80px}
h1,h2,h3{line-height:1.25;margin:1.6em 0 .5em}h1{font-size:30px;margin-top:0}h2{font-size:22px;border-bottom:1px solid var(--line);padding-bottom:6px}
a{color:var(--acc);overflow-wrap:anywhere}code,pre{font:14px/1.5 "Ubuntu Mono",ui-monospace,monospace;background:var(--code)}
code{padding:1px 4px;overflow-wrap:anywhere}:not(pre)>code{user-select:all}pre{padding:12px;overflow-x:auto}
.tbl{overflow-x:auto;margin:1em 0}table{border-collapse:collapse;width:100%;font-size:15px}
th,td{border:1px solid var(--line);padding:6px 8px;min-width:7em;text-align:left;vertical-align:top}th{background:var(--code)}
img{max-width:100%}footer{color:var(--mute);font-size:13px;margin-top:48px}
"#;

pub fn page(title: &str, parts: &[Section], footer: &str) -> String {
    format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\
         <meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'unsafe-inline'\">\
         <title>{}</title><style>{CSS}</style></head><body><main>{}<footer>{}</footer></main></body></html>\n",
        escape(title),
        body_html(parts),
        escape(footer)
    )
}

/// Markdown of all sections to HTML; section headings get their kb key as id.
pub fn body_html(parts: &[Section]) -> String {
    let (md, anchors) = joined_with_anchors(parts);
    let events = Parser::new_ext(&md, mdsplit::options()).into_offset_iter();
    let events = anchor_headings(events, &anchors);
    let events = wrap_tables(autolink(defang(events)));
    let mut out = String::new();
    html::push_html(&mut out, events.into_iter());
    out
}

/// The doc text plus a map: byte offset of each section heading -> section key.
fn joined_with_anchors(parts: &[Section]) -> (String, HashMap<usize, String>) {
    let mut md = String::new();
    let mut anchors = HashMap::new();
    for s in parts {
        if !s.heading.is_empty() {
            anchors.insert(md.len(), s.key.clone());
        }
        md.push_str(&s.heading);
        md.push_str(&s.body);
    }
    (md, anchors)
}

fn anchor_headings<'a>(
    events: impl Iterator<Item = (Event<'a>, std::ops::Range<usize>)>,
    anchors: &HashMap<usize, String>,
) -> Vec<Event<'a>> {
    events
        .map(|(ev, range)| match ev {
            Event::Start(Tag::Heading { level, classes, attrs, .. }) if anchors.contains_key(&range.start) => {
                let id = Some(CowStr::from(anchors[&range.start].clone()));
                Event::Start(Tag::Heading { level, id, classes, attrs })
            }
            other => other,
        })
        .collect()
}

/// Raw HTML in the document is shown as text, images become links, and only
/// http, https, mailto, #anchor and relative link targets are kept.
fn defang(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    events
        .into_iter()
        .map(|ev| match ev {
            Event::Html(t) | Event::InlineHtml(t) => Event::Text(t),
            Event::Start(Tag::Image { link_type, dest_url, title, id }) => {
                Event::Start(Tag::Link { link_type, dest_url: safe_url(dest_url), title, id })
            }
            Event::End(TagEnd::Image) => Event::End(TagEnd::Link),
            Event::Start(Tag::Link { link_type, dest_url, title, id }) => {
                Event::Start(Tag::Link { link_type, dest_url: safe_url(dest_url), title, id })
            }
            other => other,
        })
        .collect()
}

fn safe_url(url: CowStr<'_>) -> CowStr<'_> {
    let t = url.trim_start().to_ascii_lowercase();
    let scheme = t.split(['/', '?', '#']).next().unwrap_or("").split_once(':').map(|(s, _)| s);
    match scheme {
        None | Some("http" | "https" | "mailto") => url,
        Some(_) => CowStr::from("#"),
    }
}

/// Bare http(s) URLs in plain text become links (not inside links or code blocks).
fn autolink(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    let mut out = Vec::with_capacity(events.len());
    let mut shielded = 0usize;
    for ev in events {
        match &ev {
            Event::Start(Tag::Link { .. } | Tag::CodeBlock(_)) => shielded += 1,
            Event::End(TagEnd::Link | TagEnd::CodeBlock) => shielded = shielded.saturating_sub(1),
            Event::Text(t) if shielded == 0 && t.contains("http") => {
                out.extend(link_text(t));
                continue;
            }
            _ => {}
        }
        out.push(ev);
    }
    out
}

fn link_text(text: &str) -> Vec<Event<'static>> {
    let mut out = Vec::new();
    let mut rest = text;
    while let Some((before, url, after)) = next_url(rest) {
        if !before.is_empty() {
            out.push(Event::Text(CowStr::from(before.to_string())));
        }
        out.extend(link_events(url));
        rest = after;
    }
    if !rest.is_empty() {
        out.push(Event::Text(CowStr::from(rest.to_string())));
    }
    out
}

/// (text before, url, text after) for the first bare URL in `text`.
fn next_url(text: &str) -> Option<(&str, &str, &str)> {
    let start = [text.find("https://"), text.find("http://")].into_iter().flatten().min()?;
    let tail = &text[start..];
    let len = tail.find(|c: char| c.is_whitespace() || "<>\"'`)]".contains(c)).unwrap_or(tail.len());
    let url = tail[..len].trim_end_matches(['.', ',', ';', ':', '!', '?']);
    Some((&text[..start], url, &text[start + url.len()..]))
}

fn link_events(url: &str) -> [Event<'static>; 3] {
    let dest = CowStr::from(url.to_string());
    [
        Event::Start(Tag::Link { link_type: LinkType::Autolink, dest_url: dest.clone(), title: "".into(), id: "".into() }),
        Event::Text(dest),
        Event::End(TagEnd::Link),
    ]
}

/// Tables inside a div that scrolls sideways on a phone.
fn wrap_tables(events: Vec<Event<'_>>) -> Vec<Event<'_>> {
    let mut out = Vec::with_capacity(events.len() + 4);
    for ev in events {
        match ev {
            Event::Start(Tag::Table(_)) => {
                out.push(Event::Html("<div class=\"tbl\">".into()));
                out.push(ev);
            }
            Event::End(TagEnd::Table) => {
                out.push(ev);
                out.push(Event::Html("</div>".into()));
            }
            _ => out.push(ev),
        }
    }
    out
}

pub fn escape(text: &str) -> String {
    text.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;").replace('"', "&quot;")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sec(key: &str, heading: &str, body: &str) -> Section {
        Section { key: key.into(), heading: heading.into(), body: body.into(), updated_at: String::new() }
    }

    #[test]
    fn ids_links_tables() {
        let parts = [
            sec("_top", "", "see https://example.com/x.\n\n"),
            sec("now", "## Now\n", "|a|b|\n|-|-|\n|1|2|\n\n```\nhttps://in.code\n```\n"),
        ];
        let h = body_html(&parts);
        assert!(h.contains("<h2 id=\"now\">"), "{h}");
        assert!(h.contains("<a href=\"https://example.com/x\">https://example.com/x</a>."), "{h}");
        assert!(h.contains("<div class=\"tbl\"><table>"), "{h}");
        assert!(!h.contains("href=\"https://in.code"), "{h}");
    }
}
