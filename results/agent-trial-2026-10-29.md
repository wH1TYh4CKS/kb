# kb vs .md trial, round 2 (2026-10-29)

Same 205 docs, 10 spaces. 40 questions: 30 original + 10 held out (sampled after the last kb change, seed 4242). One run per question per mode, temperature 0.

## Agent level (a local Qwen model answers using tools; exact model, size and quantisation not recorded here)

| | correct | total tokens | median tokens / question | median time / question | tool calls |
|---|---|---|---|---|---|
| .md tools (list, grep, read) | 36/40 | 159,226 | 2,655 | 8.9 s | 69 |
| kb tools (ls, find, get, resume) | 36/40 | 145,807 | 1,836 | 8.8 s | 65 |
| held-out only: .md | 7/10 (8/10*) | 43,877 | 2,906 | 7.7 s | 18 |
| held-out only: kb | 9/10 | 40,591 | 2,446 | 6.2 s | 19 |

*h07: .md gave the right answer in a different format from the key, so it missed the strict key.

- Same accuracy, same speed, 8% fewer total tokens, typical question 31% fewer.
- One kb run (q24) looped for 39k tokens; without it kb total is about 33% lower.
- Round 1 (before find showed matching lines): kb 24/30 vs 27/30, +29% tokens, slower. The fix made the difference.

## Tool level (no model: what each lookup shows)

| | tokens shown | answer present | time / lookup |
|---|---|---|---|
| .md typical (grep, read whole file) | 189,773 | 32/40 | 0.5 ms |
| .md careful (grep -C3) | 130,732 | 32/40 | 0.8 ms |
| kb (find, get top hit) | 27,356 | 37/40 | 1.6 ms |

## What it means
- kb reads 5-7x less text and finds more answers. In a real agent most cost is the fixed prompt + tool list each turn, so the end saving is smaller: about a third per typical question, same answers, same time.
- Limits: one model, one run each, keyword-style questions. Variance not measured.

Raw logs (agent.jsonl, tool.json, agent-v1.jsonl, questions.json) are not in this repo: the questions and answers come from private documents. The figures above were taken from those logs and cannot be recomputed from this repository.
