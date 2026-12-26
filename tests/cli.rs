//! End-to-end: run the real binary against a throwaway spaces root.
use std::path::Path;
use std::process::{Command, Output, Stdio};
use std::io::Write;

fn kb(root: &Path, space: &str, args: &[&str]) -> Output {
    kb_stdin(root, space, args, "")
}

fn kb_stdin(root: &Path, space: &str, args: &[&str], stdin: &str) -> Output {
    let mut child = Command::new(env!("CARGO_BIN_EXE_kb"))
        .args(["--space", space])
        .args(args)
        .env("KB_ROOT", root)
        .env("KB_WHO", "test")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    // A refused command exits before it reads stdin, so a closed pipe is fine here.
    match child.stdin.take().unwrap().write_all(stdin.as_bytes()) {
        Err(e) if e.kind() != std::io::ErrorKind::BrokenPipe => panic!("{e}"),
        _ => {}
    }
    child.wait_with_output().unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn setup() -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    for s in ["a", "b"] {
        std::fs::create_dir(dir.path().join(s)).unwrap();
    }
    dir
}

const MD: &str = "# Plan A\nintro https://example.com\n\n## Now\nbuild the store\n\n| x | y |\n|---|---|\n| 1 | 2 |\n\n## Next\n```sh\n# comment\n```\n";

fn import(root: &Path, space: &str, rel: &str, text: &str) -> Output {
    let path = root.join(space).join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, text).unwrap();
    kb(root, space, &["import", path.to_str().unwrap()])
}

#[test]
fn import_export_round_trip_and_get() {
    let d = setup();
    let o = import(d.path(), "a", "plans/x.md", MD);
    assert!(o.status.success(), "{o:?}");
    assert_eq!(out(&kb(d.path(), "a", &["export", "plans/x"])), MD);
    assert_eq!(out(&kb(d.path(), "a", &["get", "plans/x#now"])), "## Now\nbuild the store\n\n| x | y |\n|---|---|\n| 1 | 2 |\n\n");
    let outline = out(&kb(d.path(), "a", &["get", "plans/x"]));
    assert_eq!(outline.lines().count(), 3, "{outline}");
}

#[test]
fn find_hits_section() {
    let d = setup();
    import(d.path(), "a", "plans/x.md", MD);
    let o = out(&kb(d.path(), "a", &["find", "store"]));
    assert!(o.starts_with("plans/x#now\n    build the store"), "{o}");
}

#[test]
fn put_refuses_stale_write() {
    let d = setup();
    let first = kb_stdin(d.path(), "a", &["--json", "put", "progress#resume"], "v1");
    let v: serde_json::Value = serde_json::from_slice(&first.stdout).unwrap();
    let ts = v["updated_at"].as_str().unwrap().to_string();
    assert!(kb_stdin(d.path(), "a", &["put", "progress#resume", "--if-updated", &ts], "v2").status.success());
    let stale = kb_stdin(d.path(), "a", &["put", "progress#resume", "--if-updated", &ts], "v3");
    assert_eq!(stale.status.code(), Some(4));
    assert_eq!(out(&kb(d.path(), "a", &["resume"])), "## resume\nv2\n");
}

#[test]
fn ledger_cannot_be_edited() {
    let d = setup();
    assert!(kb(d.path(), "a", &["ledger", "add", "step 1", "done", "--proof", "kb://a/x"]).status.success());
    let conn = rusqlite::Connection::open(d.path().join("a/kb.db")).unwrap();
    assert!(conn.execute("UPDATE ledger SET result = 'faked'", []).is_err());
    assert!(conn.execute("DELETE FROM ledger", []).is_err());
    assert!(out(&kb(d.path(), "a", &["ledger", "tail"])).contains("step 1 · done"));
}

#[test]
fn parallel_writers_do_not_corrupt() {
    let d = setup();
    kb(d.path(), "a", &["ledger", "add", "init", "ok"]);
    let root = d.path().to_path_buf();
    let threads: Vec<_> = (0..8)
        .map(|i| {
            let root = root.clone();
            std::thread::spawn(move || {
                for j in 0..10 {
                    let what = format!("w{i}-{j}");
                    assert!(kb(&root, "a", &["ledger", "add", &what, "ok"]).status.success());
                    assert!(kb_stdin(&root, "a", &["put", &format!("notes#t{i}")], &what).status.success());
                }
            })
        })
        .collect();
    threads.into_iter().for_each(|t| t.join().unwrap());
    let conn = rusqlite::Connection::open(root.join("a/kb.db")).unwrap();
    let n: i64 = conn.query_row("SELECT count(*) FROM ledger", [], |r| r.get(0)).unwrap();
    let ok: String = conn.query_row("PRAGMA integrity_check", [], |r| r.get(0)).unwrap();
    assert_eq!((n, ok.as_str()), (81, "ok"));
}

#[test]
fn other_space_private_denied_public_allowed() {
    let d = setup();
    import(d.path(), "b", "progress.md", "# secret\nx\n");
    import(d.path(), "b", "reports/r.md", "# open report\nfindings here\n");
    assert_eq!(kb(d.path(), "a", &["get", "b:progress"]).status.code(), Some(5));
    assert!(kb(d.path(), "a", &["get", "b:reports/r#open-report"]).status.success());
    assert_eq!(kb_stdin(d.path(), "a", &["put", "b:reports/r#x"], "y").status.code(), Some(5));
    kb(d.path(), "a", &["ledger", "add", "init", "ok"]);
    let hits = out(&kb(d.path(), "a", &["find", "--all-public", "findings"]));
    assert!(hits.contains("b:reports/r#open-report"), "{hits}");
    assert!(out(&kb(d.path(), "a", &["find", "--all-public", "secret"])).is_empty());
    assert!(kb(d.path(), "a", &["check-proof", "kb://b/reports/r#open-report"]).status.success());
    assert_eq!(kb(d.path(), "a", &["check-proof", "kb://b/progress"]).status.code(), Some(5));
}

#[test]
fn page_is_self_contained() {
    let d = setup();
    import(d.path(), "a", "plans/x.md", MD);
    let o = kb(d.path(), "a", &["page", "plans/x"]);
    let path = out(&o).trim().to_string();
    let html = std::fs::read_to_string(&path).unwrap();
    assert!(html.contains("<h2 id=\"now\">"));
    assert!(html.contains("<div class=\"tbl\"><table>"));
    assert!(html.contains("href=\"https://example.com\""));
    for bad in ["<script", "<link", "src=\"http", "@import"] {
        assert!(!html.contains(bad), "external load: {bad}");
    }
}

#[test]
fn page_of_foreign_doc_is_written_to_own_space() {
    let d = setup();
    import(d.path(), "b", "reports/r.md", "# open report\nfindings here\n");
    let o = kb(d.path(), "a", &["page", "b:reports/r"]);
    assert!(o.status.success(), "{o:?}");
    let path = std::path::PathBuf::from(out(&o).trim());
    assert!(path.starts_with(d.path().join("a")), "page written outside own space: {}", path.display());
    assert!(!d.path().join("b/pages").exists(), "foreign space was written to");
}

#[test]
fn find_ids_feed_get_and_rm_removes() {
    let d = setup();
    import(d.path(), "a", "plans/x.md", MD);
    let id = out(&kb(d.path(), "a", &["find", "store"])).lines().next().unwrap().to_string();
    assert!(kb(d.path(), "a", &["get", &id]).status.success(), "{id}");
    assert!(kb(d.path(), "a", &["rm", "plans/x"]).status.success());
    assert_eq!(kb(d.path(), "a", &["get", "plans/x"]).status.code(), Some(3));
    assert!(out(&kb(d.path(), "a", &["find", "store"])).is_empty());
}

#[test]
fn get_then_put_keeps_the_heading_single() {
    let d = setup();
    import(d.path(), "a", "plans/x.md", MD);
    for _ in 0..2 {
        let section = out(&kb(d.path(), "a", &["get", "plans/x#now"]));
        assert!(kb_stdin(d.path(), "a", &["put", "plans/x#now"], &section).status.success());
    }
    assert_eq!(out(&kb(d.path(), "a", &["export", "plans/x"])), MD);
}

#[test]
fn page_neutralises_scripts_and_remote_loads() {
    let d = setup();
    let hostile = "# T\n## S\n<script>alert(1)</script>\n\n<img src=x onerror=alert(2)>\n\n![i](https://example.com/p.png)\n\n[c](javascript:alert(3))\n\n[ok](https://example.com/ok) [rel](other.md) [mail](mailto:a@b.c)\n\n|x|y|\n|-|-|\n|1|2|\n";
    import(d.path(), "a", "plans/h.md", hostile);
    let path = out(&kb(d.path(), "a", &["page", "plans/h"])).trim().to_string();
    let html = std::fs::read_to_string(&path).unwrap();
    for bad in ["<script", "<img", "javascript:", "src=\"", "<iframe"] {
        assert!(!html.contains(bad), "live content: {bad}\n{html}");
    }
    for good in ["href=\"https://example.com/ok\"", "href=\"other.md\"", "href=\"mailto:a@b.c\"", "<div class=\"tbl\"><table>", "Content-Security-Policy"] {
        assert!(html.contains(good), "missing: {good}\n{html}");
    }
}

#[test]
fn json_flag_gives_json_on_every_command_and_error() {
    let d = setup();
    import(d.path(), "a", "plans/x.md", MD);
    let md_path = d.path().join("a/plans/x.md");
    let ok: &[&[&str]] = &[
        &["ls"], &["get", "plans/x"], &["get", "plans/x#now"], &["find", "store"],
        &["page", "plans/x"], &["export", "plans/x"], &["check-proof", "kb://a/plans/x#now"],
        &["ledger", "add", "w", "r"], &["ledger", "tail"], &["import", "--doc", "plans/y", md_path.to_str().unwrap()],
        &["rm", "plans/y"],
    ];
    for args in ok {
        let mut full = vec!["--json"];
        full.extend(*args);
        let o = kb(d.path(), "a", &full);
        assert!(o.status.success(), "{args:?}: {o:?}");
        serde_json::from_slice::<serde_json::Value>(&o.stdout).unwrap_or_else(|e| panic!("{args:?}: not JSON: {e}: {}", out(&o)));
    }
    kb_stdin(d.path(), "a", &["put", "progress#resume"], "v");
    let o = kb(d.path(), "a", &["--json", "resume"]);
    serde_json::from_slice::<serde_json::Value>(&o.stdout).unwrap();
    let bad = kb(d.path(), "a", &["--json", "get", "nope"]);
    assert_eq!(bad.status.code(), Some(3));
    let e: serde_json::Value = serde_json::from_slice(&bad.stderr).unwrap();
    assert_eq!(e["code"], 3, "{e}");
    assert!(e["error"].as_str().unwrap().starts_with("not found"));
}

#[test]
fn import_flags_and_proof_and_search_index_follow_the_data() {
    let d = setup();
    // --private beats the public path rule; a reports/ file is public by default
    let path = d.path().join("a/reports/r.md");
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, "# R\n## S\nalpha beta\n").unwrap();
    assert!(kb(d.path(), "a", &["import", path.to_str().unwrap()]).status.success());
    assert!(kb(d.path(), "b", &["get", "a:reports/r"]).status.success());
    assert!(kb(d.path(), "a", &["import", "--private", path.to_str().unwrap()]).status.success());
    assert_eq!(kb(d.path(), "b", &["get", "a:reports/r"]).status.code(), Some(5));
    // a proof path that does not exist is refused, an existing one is accepted
    assert_eq!(kb(d.path(), "a", &["check-proof", "/nonexistent/proof.txt"]).status.code(), Some(3));
    assert!(kb(d.path(), "a", &["check-proof", path.to_str().unwrap()]).status.success());
    // after a put removes a word, find no longer returns the section
    kb_stdin(d.path(), "a", &["put", "notes#n"], "uniqueword here\n");
    assert!(out(&kb(d.path(), "a", &["find", "uniqueword"])).contains("notes#n"));
    kb_stdin(d.path(), "a", &["put", "notes#n"], "something else\n");
    assert!(out(&kb(d.path(), "a", &["find", "uniqueword"])).is_empty());
}

/// Import a doc with `first` as the visibility flag, import it again without one,
/// then report whether another space can read it.
fn readable_after_reimport(rel: &str, first: &str) -> bool {
    let d = setup();
    import(d.path(), "a", rel, MD);
    let path = d.path().join("a").join(rel);
    assert!(kb(d.path(), "a", &["import", path.to_str().unwrap(), first]).status.success());
    assert!(import(d.path(), "a", rel, MD).status.success());
    let id = format!("a:{}", rel.trim_end_matches(".md"));
    kb(d.path(), "b", &["get", &id]).status.success()
}

#[test]
fn reimport_without_a_flag_keeps_a_public_doc_public() {
    assert!(readable_after_reimport("plans/x.md", "--public"));
}

#[test]
fn reimport_without_a_flag_keeps_a_private_doc_private() {
    assert!(!readable_after_reimport("results/x.md", "--private"));
}

#[test]
fn reimport_with_a_flag_changes_visibility() {
    let d = setup();
    import(d.path(), "a", "results/x.md", MD);
    let path = d.path().join("a/results/x.md");
    assert!(kb(d.path(), "a", &["import", path.to_str().unwrap(), "--private"]).status.success());
    assert_eq!(kb(d.path(), "b", &["get", "a:results/x"]).status.code(), Some(5));
}
