//! One function per CLI command. Each loads, calls the core, prints.
use crate::access::{self, Ctx};
use crate::error::{KbError, Result};
use crate::sections::{self, Doc};
use crate::target::{self, Target};
use crate::{ledger, mdsplit, render, search, space};
use serde_json::json;
use std::io::Read;
use std::path::{Path, PathBuf};

pub const RESUME_DOC: &str = "progress";
pub const RESUME_KEY: &str = "resume";
const FIND_LIMIT: u32 = 10;

pub fn ls(ctx: &Ctx, json: bool) -> Result<()> {
    let conn = ctx.own_store()?;
    let docs = sections::docs(&conn)?;
    if json {
        let rows: Vec<_> = docs.iter().map(doc_json).collect();
        return print_json(json!(rows));
    }
    for d in docs {
        println!("{}\t{}\t{}\t{}\t{}", d.id, d.kind, d.visibility, d.updated_at, d.title);
    }
    Ok(())
}

pub fn get(ctx: &Ctx, raw: &str, json: bool) -> Result<()> {
    let t = target::parse(raw)?;
    let space = t.space.clone().unwrap_or_else(|| ctx.own.clone());
    let conn = ctx.read_store(&space)?;
    ctx.readable_doc(&conn, &space, &t.doc)?;
    match &t.key {
        Some(key) => print_section(&conn, &space, &t, key, json),
        None => print_outline(&conn, &t.doc, json),
    }
}

fn print_section(conn: &rusqlite::Connection, space: &str, t: &Target, key: &str, json: bool) -> Result<()> {
    let s = sections::get(conn, &t.doc, key)?.ok_or_else(|| KbError::NotFound(t.uri(space)))?;
    if json {
        return print_json(json!({"id": t.uri(space), "heading": s.heading, "body": s.body, "updated_at": s.updated_at}));
    }
    print!("{}{}", s.heading, s.body);
    eprintln!("updated_at={}", s.updated_at);
    Ok(())
}

/// A doc without #section prints its section list, never the whole text.
fn print_outline(conn: &rusqlite::Connection, doc_id: &str, json: bool) -> Result<()> {
    let parts = sections::list(conn, doc_id)?;
    if json {
        let rows: Vec<_> = parts
            .iter()
            .map(|s| json!({"key": s.key, "heading": s.heading.trim_end(), "bytes": s.body.len(), "updated_at": s.updated_at}))
            .collect();
        return print_json(json!(rows));
    }
    for s in parts {
        println!("{}#{}\t{}B\t{}\t{}", doc_id, s.key, s.body.len(), s.updated_at, s.heading.trim_end());
    }
    Ok(())
}

pub struct PutArgs<'a> {
    pub target: &'a str,
    pub file: Option<&'a Path>,
    pub if_updated: Option<&'a str>,
    pub heading: Option<&'a str>,
}

pub fn put(ctx: &Ctx, args: PutArgs, json: bool) -> Result<()> {
    let t = target::parse(args.target)?;
    access::refuse_foreign_write(&ctx.own, t.space.as_deref())?;
    let key = t.key.as_deref().ok_or_else(|| KbError::Bad("put needs doc#section".into()))?;
    let body = read_input(args.file)?;
    let mut conn = ctx.own_store()?;
    let at = sections::put(&mut conn, &t.doc, key, &body, args.heading, args.if_updated, &space::who())?;
    if json {
        return print_json(json!({"id": t.uri(&ctx.own), "updated_at": at}));
    }
    println!("{} updated_at={at}", t.uri(&ctx.own));
    Ok(())
}

/// File contents, or stdin when no file (or "-") is given.
fn read_input(file: Option<&Path>) -> Result<String> {
    match file {
        Some(p) if p != Path::new("-") => Ok(std::fs::read_to_string(p)?),
        _ => {
            let mut s = String::new();
            std::io::stdin().read_to_string(&mut s)?;
            Ok(s)
        }
    }
}

/// The one current resume note: progress#resume, else the whole progress doc.
pub fn resume(ctx: &Ctx, json: bool) -> Result<()> {
    let conn = ctx.own_store()?;
    let section = match sections::get(&conn, RESUME_DOC, RESUME_KEY)? {
        Some(s) => s,
        None => whole_progress(&conn)?,
    };
    if json {
        return print_json(json!({"space": ctx.own, "key": section.key, "body": section.body, "updated_at": section.updated_at}));
    }
    print!("{}{}", section.heading, section.body);
    eprintln!("kb://{}/{RESUME_DOC}#{} updated_at={}", ctx.own, section.key, section.updated_at);
    Ok(())
}

fn whole_progress(conn: &rusqlite::Connection) -> Result<sections::Section> {
    let parts = sections::list(conn, RESUME_DOC)?;
    let updated_at = parts.iter().map(|s| s.updated_at.clone()).max().ok_or_else(|| {
        KbError::NotFound(format!("{RESUME_DOC}#{RESUME_KEY}; set it: kb put {RESUME_DOC}#{RESUME_KEY} -f note.md"))
    })?;
    eprintln!("note: no {RESUME_DOC}#{RESUME_KEY} section yet, showing all of {RESUME_DOC}");
    let body = sections::to_markdown(&parts);
    Ok(sections::Section { key: "_all".into(), heading: String::new(), body, updated_at })
}

pub fn ledger_add(ctx: &Ctx, what: &str, result: &str, proof: Option<&str>, json: bool) -> Result<()> {
    let conn = ctx.own_store()?;
    let n = ledger::add(&conn, &space::who(), what, result, proof)?;
    if json {
        return print_json(json!({"n": n}));
    }
    println!("ledger #{n}");
    Ok(())
}

pub fn ledger_tail(ctx: &Ctx, count: u32, json: bool) -> Result<()> {
    let conn = ctx.own_store()?;
    let entries = ledger::tail(&conn, count)?;
    if json {
        let rows: Vec<_> = entries
            .iter()
            .map(|e| json!({"n": e.n, "at": e.at, "who": e.who, "what": e.what, "result": e.result, "proof": e.proof}))
            .collect();
        return print_json(json!(rows));
    }
    for e in entries {
        let proof = e.proof.map(|p| format!(" · proof: {p}")).unwrap_or_default();
        println!("#{} {} · {} · {} · {}{proof}", e.n, &e.at[..10.min(e.at.len())], e.who, e.what, e.result);
    }
    Ok(())
}

pub fn find(ctx: &Ctx, words: &[String], all_public: bool, json: bool) -> Result<()> {
    let all_words = search::fts_query(words, " ");
    if all_words.is_empty() {
        return Err(KbError::Bad("find needs words".into()));
    }
    let terms = search::terms(words);
    let mut hits = search_hits(ctx, &all_words, &terms, all_public)?;
    if hits.is_empty() {
        hits = search_hits(ctx, &search::fts_query(words, " OR "), &terms, all_public)?;
    }
    if json {
        let rows: Vec<_> = hits
            .iter()
            .map(|h| json!({"id": hit_id(&ctx.own, h), "snippet": h.snippet, "lines": h.lines}))
            .collect();
        return print_json(json!(rows));
    }
    for h in hits {
        print_hit(&ctx.own, &h);
    }
    Ok(())
}

/// Id line, then the section's matching lines indented (the snippet when no line matches).
fn print_hit(own: &str, h: &search::Hit) {
    println!("{}", hit_id(own, h));
    if h.lines.is_empty() {
        println!("    {}", h.snippet);
    }
    for line in &h.lines {
        println!("    {line}");
    }
}

/// A hit id that `kb get` takes as-is: `doc#key` in your own space, `space:doc#key` elsewhere.
fn hit_id(own: &str, h: &search::Hit) -> String {
    if h.space == own {
        return format!("{}#{}", h.doc, h.key);
    }
    format!("{}:{}#{}", h.space, h.doc, h.key)
}

pub fn rm(ctx: &Ctx, raw: &str, json: bool) -> Result<()> {
    let t = target::parse(raw)?;
    access::refuse_foreign_write(&ctx.own, t.space.as_deref())?;
    let mut conn = ctx.own_store()?;
    if !sections::remove_doc(&mut conn, &t.doc)? {
        return Err(KbError::NotFound(format!("doc {}", t.doc)));
    }
    if json {
        return print_json(json!({"removed": format!("kb://{}/{}", ctx.own, t.doc)}));
    }
    println!("removed kb://{}/{}", ctx.own, t.doc);
    Ok(())
}

/// Every word must match first; when nothing does, any word may (ranked best first).
fn search_hits(ctx: &Ctx, query: &str, terms: &[String], all_public: bool) -> Result<Vec<search::Hit>> {
    if all_public {
        return search::across(&ctx.root, &ctx.own, query, terms, FIND_LIMIT);
    }
    search::in_store(&ctx.own_store()?, &ctx.own, query, terms, false, FIND_LIMIT)
}

pub fn page(ctx: &Ctx, raw: &str, out: Option<&Path>, json: bool) -> Result<()> {
    let t = target::parse(raw)?;
    let space = t.space.clone().unwrap_or_else(|| ctx.own.clone());
    let conn = ctx.read_store(&space)?;
    let doc = ctx.readable_doc(&conn, &space, &t.doc)?;
    let parts = sections::list(&conn, &doc.id)?;
    let footer = format!("kb://{space}/{} · updated {} ", doc.id, doc.updated_at);
    let html = render::page(&doc.title, &parts, &footer);
    let path = out.map(Path::to_path_buf).unwrap_or_else(|| default_page_path(&ctx.root, &ctx.own, &space, &doc.id));
    write_file(&path, &html)?;
    if json {
        return print_json(json!({"id": format!("kb://{space}/{}", doc.id), "path": path.display().to_string()}));
    }
    println!("{}", path.display());
    Ok(())
}

/// <root>/<own>/pages/<doc>.html; a foreign doc goes to <root>/<own>/pages/<space>/<doc>.html
/// so other spaces stay read-only and an own doc with the same id is not overwritten.
fn default_page_path(root: &Path, own: &str, space: &str, doc_id: &str) -> PathBuf {
    let pages = root.join(own).join("pages");
    let pages = if space == own { pages } else { pages.join(space) };
    pages.join(format!("{doc_id}.html"))
}

fn write_file(path: &Path, text: &str) -> Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    Ok(std::fs::write(path, text)?)
}

pub struct ImportArgs<'a> {
    pub file: &'a Path,
    pub doc: Option<&'a str>,
    pub public: Option<bool>,
    pub level: u8,
    /// Split flat lists into one section per entry (auto for lessons/ledger)
    pub entries: bool,
}

pub fn import(ctx: &Ctx, args: ImportArgs, json: bool) -> Result<()> {
    let text = std::fs::read_to_string(args.file)?;
    let meta = import_meta(ctx, &args, &text)?;
    let parts = mdsplit::split(&text, args.level);
    let parts = if args.entries || matches!(meta.kind.as_str(), "lessons" | "ledger") {
        mdsplit::split_entries(parts)
    } else {
        parts
    };
    let mut conn = ctx.own_store()?;
    let at = sections::replace_doc(&mut conn, &meta, &parts, &space::who())?;
    if json {
        return print_json(json!({"id": format!("kb://{}/{}", ctx.own, meta.id), "sections": parts.len(), "updated_at": at}));
    }
    println!("kb://{}/{} {} sections ({}, {})", ctx.own, meta.id, parts.len(), meta.kind, meta.visibility);
    Ok(())
}

fn import_meta(ctx: &Ctx, args: &ImportArgs, text: &str) -> Result<Doc> {
    let file = std::fs::canonicalize(args.file)?;
    let space_dir = std::fs::canonicalize(ctx.root.join(&ctx.own)).unwrap_or_else(|_| ctx.root.join(&ctx.own));
    let id = args.doc.map(str::to_string).unwrap_or_else(|| access::doc_id_for(&space_dir, &file));
    target::validate_doc_id(&id)?;
    // Without a flag a re-import keeps the stored visibility; the path only decides for a new doc.
    let public = match args.public {
        Some(public) => public,
        None => match sections::doc(&ctx.own_store()?, &id)? {
            Some(doc) => doc.visibility == "public",
            None => access::public_by_path(&id),
        },
    };
    Ok(Doc {
        title: mdsplit::title(text).unwrap_or_else(|| id.clone()),
        kind: access::kind_for(&id).to_string(),
        visibility: if public { "public" } else { "private" }.to_string(),
        updated_at: String::new(),
        id,
    })
}

pub fn export(ctx: &Ctx, raw: &str, out: Option<&Path>, json: bool) -> Result<()> {
    let t = target::parse(raw)?;
    let space = t.space.clone().unwrap_or_else(|| ctx.own.clone());
    let conn = ctx.read_store(&space)?;
    let doc = ctx.readable_doc(&conn, &space, &t.doc)?;
    let text = sections::to_markdown(&sections::list(&conn, &doc.id)?);
    let id = format!("kb://{space}/{}", doc.id);
    match (out, json) {
        (Some(p), false) => write_file(p, &text),
        (Some(p), true) => {
            write_file(p, &text)?;
            print_json(json!({"id": id, "path": p.display().to_string()}))
        }
        (None, true) => print_json(json!({"id": id, "markdown": text})),
        (None, false) => {
            print!("{text}");
            Ok(())
        }
    }
}

/// A proof is a readable kb section/doc, or an existing file path.
pub fn check_proof(ctx: &Ctx, raw: &str, json: bool) -> Result<()> {
    if !raw.starts_with("kb://") {
        return check_path_proof(raw, json);
    }
    let t = target::parse(raw)?;
    let space = t.space.clone().unwrap_or_else(|| ctx.own.clone());
    let conn = ctx.read_store(&space)?;
    ctx.readable_doc(&conn, &space, &t.doc)?;
    if let Some(key) = &t.key {
        sections::get(&conn, &t.doc, key)?.ok_or_else(|| KbError::NotFound(t.uri(&space)))?;
    }
    if json {
        return print_json(json!({"ok": true, "target": t.uri(&space)}));
    }
    println!("ok {}", t.uri(&space));
    Ok(())
}

fn check_path_proof(raw: &str, json: bool) -> Result<()> {
    let path = expand_home(raw);
    if !path.exists() {
        return Err(KbError::NotFound(format!("proof path {raw}")));
    }
    if json {
        return print_json(json!({"ok": true, "target": path.display().to_string()}));
    }
    println!("ok {}", path.display());
    Ok(())
}

fn expand_home(raw: &str) -> PathBuf {
    match raw.strip_prefix("~/") {
        Some(rest) => PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(rest),
        None => PathBuf::from(raw),
    }
}

fn doc_json(d: &Doc) -> serde_json::Value {
    json!({"id": d.id, "title": d.title, "kind": d.kind, "visibility": d.visibility, "updated_at": d.updated_at})
}

fn print_json(v: serde_json::Value) -> Result<()> {
    println!("{v}");
    Ok(())
}
