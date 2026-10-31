# kb — knowledge store for AI agents

AI agents waste most of their budget reading whole files to find one paragraph. `kb` stores documents as sections in SQLite, so an agent searches, gets the one section it needs, and writes back to one section without clobbering anyone else. People get a clean HTML page of any document.

## Results

Tested against the usual approach (agent greps and reads raw Markdown) on 205 real documents, 40 questions including 10 held-out questions written after the last code change. Local Qwen 27B agent, temperature 0. Full write-up: [results/agent-trial-2026-10-29.md](results/agent-trial-2026-10-29.md).

| | Correct | Median tokens per question |
|---|---|---|
| Raw Markdown tools | 36/40 | 2,655 |
| kb tools | 36/40 | 1,836 (−31%) |

- Same accuracy and speed; held-out questions 9/10 vs 7/10.
- Per lookup, kb shows 5–7× less text and contains the answer more often (37/40 vs 32/40).
- The first version lost (24/30 vs 27/30). The fix was making search print the matching lines, not just document names. Measured again after the fix, with new questions.
- Limits: one model, one run per question.

## Built with

Rust, SQLite (WAL, FTS5 full-text search, triggers for an append-only ledger). Tests: `cargo test --release`.

## Usage


```sh
kb ls                                  # docs in this space (space = cwd under ~/spaces, or --space)
kb get plans/x                         # section list of a doc
kb get plans/x#now                     # one section; prints updated_at on stderr
kb get research:reports/y#summary      # another space: public docs only
echo "text" | kb put progress#resume --if-updated <ts>   # exit 4 if someone wrote in between
kb resume                              # progress#resume (falls back to first progress section)
kb ledger add "what" "result" --proof kb://dev/plans/x#now
kb ledger tail 5
kb find words here [--all-public]   # ids print in the form `kb get` takes; no all-words hit -> any-word
kb page plans/x [-o out.html]          # default: <space>/pages/<doc>.html
kb import PROGRESS.md [--doc id] [--public|--private] [--level 2] [--entries]   # LESSONS/LEDGER: one section per entry, automatic
kb rm plans/x                          # drop a doc from the store (not the .md, never the ledger)
kb export progress [-o file.md]        # byte-identical to the imported file
kb check-proof kb://space/doc#section  # or a file path
```

Rules built in: ledger is append-only (SQLite triggers); writes only to your own space; other spaces' docs readable only when public (reports/, results/, newsletter/issues/, jobs/*/check/, LAYOUT). Exit codes: 2 usage, 3 not found, 4 stale, 5 denied. `--json` on every command. Writer name: `$KB_WHO`, else `$USER`. Tests: `cargo test --release`.
