# kb — knowledge store for AI agents

`kb` is a small command-line tool that keeps documents as sections in SQLite. An agent searches, reads one section, and writes one section back, instead of reading whole files. A section write can be refused when someone else changed it in between (`--if-updated`). People get a clean HTML page of any document. One Rust program, no model, no account, no service.

## Quick start

Needs Rust 1.89 or newer (set as `rust-version` in `Cargo.toml`, taken from a dependency; built here with 1.99).

```sh
cargo install --path .           # installs `kb`
sh examples/demo.sh              # two invented documents, in a temporary folder
```

A space is one folder under `$KB_ROOT` (default `~/spaces`). The demo sets `KB_ROOT` to a temporary folder and deletes it at the end. Output (times replaced by `<time>`):

```text
$ kb --space alpha import launch-plan.md
kb://alpha/plans/launch 4 sections (plan, private)
$ kb --space alpha get plans/launch
plans/launch#launch-plan	35B	<time>	# Launch plan
plans/launch#goals	72B	<time>	## Goals
plans/launch#schedule	110B	<time>	## Schedule
plans/launch#risks	68B	<time>	## Risks
$ kb --space alpha find payment
plans/launch#risks
    The payment provider may need an extra week to approve the account.
$ kb --space alpha get plans/launch#risks
## Risks
The payment provider may need an extra week to approve the account.
$ echo "Approval expected on Friday." | kb --space alpha put plans/launch#risks --if-updated $TS
kb://alpha/plans/launch#risks updated_at=<time>
$ the same put again with the old $TS (someone wrote in between)
kb: stale: section changed since you read it (now updated_at=<time>); re-read with `kb get`, merge, retry with --if-updated <time>
exit code 4
$ kb --space beta import release-notes.md --doc reports/notes   # reports/ is public
kb://beta/reports/notes 3 sections (report, public)
$ kb --space alpha find --all-public offline
beta:reports/notes#summary
    Version 1.0 adds offline mode and a faster start-up.
beta:reports/notes#known-issues
    Offline mode does not sync attachments larger than 10 MB.
$ kb --space alpha page plans/launch   # one HTML page for people
<root>/alpha/pages/plans/launch.html
$ kb --space beta get alpha:plans/launch   # alpha is private to alpha
kb: denied: alpha:plans/launch is private to space alpha
exit code 5
```

## Results

Tested against the usual approach (agent greps and reads raw Markdown) on 205 private documents (not published), 40 questions: 30 from the first round plus 10 held-out questions sampled after the last code change. A local Qwen model, temperature 0, one run per question. Full write-up: [results/agent-trial-2026-10-29.md](results/agent-trial-2026-10-29.md). The raw logs are not in this repo, so the figures cannot be recomputed from here.

| | Correct (all 40) | Original 30 | Held-out 10 | Total tokens | Median tokens per question |
|---|---|---|---|---|---|
| Raw Markdown tools | 36 | 29 | 7 (8 with a lenient key) | 159,226 | 2,655 |
| kb tools | 36 | 27 | 9 | 145,807 (−8%) | 1,836 (−31%) |

- Same accuracy and speed overall. kb used 8% fewer tokens in total and 31% fewer for the typical question. One kb run looped for 39k tokens.
- Per lookup, without a model, kb shows 5–7× less text and contains the answer more often (37/40 vs 32/40).
- The first version lost (24/30 vs 27/30). The fix was making search print the matching lines, not just document names. The second round reuses those 30 questions and adds 10 new ones.
- Limits: one model, one run per question, no variance measured.

## Built with

Rust, SQLite (WAL, FTS5 full-text search, triggers for an append-only ledger). Tests: `cargo test --release`.

## Usage


```sh
kb ls                                  # docs in this space (space = cwd under $KB_ROOT, default ~/spaces, or --space)
kb get plans/x                         # section list of a doc
kb get plans/x#now                     # one section; prints updated_at on stderr
kb get research:reports/y#summary      # another space: public docs only
echo "text" | kb put progress#resume --if-updated <ts>   # exit 4 if someone wrote in between
kb resume                              # progress#resume; without it, the whole progress doc
kb ledger add "what" "result" --proof kb://dev/plans/x#now
kb ledger tail 5
kb find words here [--all-public]   # ids print in the form `kb get` takes; no all-words hit -> any-word
kb page plans/x [-o out.html]          # default: <space>/pages/<doc>.html
kb import PROGRESS.md [--doc id] [--public|--private] [--level 2] [--entries]   # LESSONS/LEDGER: one section per entry, automatic
kb rm plans/x                          # drop a doc from the store (not the .md, never the ledger)
kb export progress [-o file.md]        # byte-identical to the imported file
kb check-proof kb://space/doc#section  # or a file path
```

Rules built in:

1. The ledger is append-only (SQLite triggers).
2. Spaces prevent accidents between cooperating agents. They are not a security boundary: `--space` (and `kb resume <space>`) chooses which space acts, so anyone who can run `kb` can act as any space. For real separation use file permissions or separate system users.
3. Acting as one space, you write only there, and read another space's docs only when they are public. Import marks `reports/`, `results/`, `newsletter/issues/`, `jobs/*/check/` and `layout` as public; a doc first created by `put` is private.
4. `put` replaces the section body. A first line equal to the stored heading is dropped, so `kb get x#s | kb put x#s` changes nothing. `--if-updated <ts>` refuses the write (exit 4) when the section changed since you read it; without the flag the last writer wins.
5. `import` replaces the whole document, including sections added later with `put`.
6. `page` shows raw HTML in a document as text, keeps only http, https, mailto, anchor and relative link targets, shows images as links, and sets a Content-Security-Policy.
7. Exit codes: 1 store or file error, 2 usage, 3 not found, 4 stale, 5 denied.
8. `--json` prints JSON on every command; an error prints `{"error": ..., "code": ...}` on stderr. Usage errors from the argument parser are plain text.
9. Writer name: `$KB_WHO`, else `$USER`.

Tests: `cargo test --release`.
