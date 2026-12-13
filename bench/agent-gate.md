# Agent gate (T-030)

Provider: `mock`

- Agent-drafted segments: 1022
- With zero tag or number QA errors: 189 (18.5%)
- Reimport byte checks: all clean

| File | Drafted | Clean (tags, numbers) | Reimport | Note |
|---|---|---|---|---|
| xliff12/01-basic.xlf | 1 | 1 | ok |  |
| xliff12/02-nested-tags.xlf | 1 | 1 | ok |  |
| xliff12/03-empty-targets.xlf | 2 | 2 | ok |  |
| xliff12/04-missing-targets.xlf | 2 | 2 | ok |  |
| xliff12/05-locked.xlf | 1 | 1 | ok |  |
| xliff12/06-notes.xlf | 1 | 1 | ok |  |
| xliff12/07-cjk.xlf | 0 | 0 | ok |  |
| xliff12/08-rtl.xlf | 0 | 0 | ok |  |
| xliff12/09-emoji.xlf | 1 | 1 | ok |  |
| xliff12/10-crlf.xlf | 1 | 1 | ok |  |
| xliff12/11-bom.xlf | 0 | 0 | ok |  |
| xliff12/12-large.xlf | 833 | 0 | ok |  |
| xliff12/13-entities-cdata.xlf | 1 | 1 | ok |  |
| xliff2/01-states.xlf | 2 | 2 | ok |  |
| xliff2/02-multi-segment.xlf | 1 | 1 | ok |  |
| xliff2/03-inline-locked.xlf | 2 | 2 | ok |  |
| xliff2/04-v21-crlf-bom.xlf | 1 | 1 | ok |  |
| sdlxliff/01-conf-levels.sdlxliff | 1 | 1 | ok |  |
| sdlxliff/02-multi-segment.sdlxliff | 1 | 1 | ok |  |
| sdlxliff/03-tags-locked.sdlxliff | 0 | 0 | ok |  |
| sdlxliff/04-crlf-bom.sdlxliff | 1 | 1 | ok |  |
| mqxliff/01-statuses.mqxliff | 2 | 2 | ok |  |
| mqxliff/02-tags-locked.mqxliff | 0 | 0 | ok |  |
| mqxliff/03-crlf-bom.mqxliff | 1 | 1 | ok |  |
| generated/job-2000-words.xlf | 163 | 163 | ok |  |
| pkg/sample.sdlppx -> .sdlrpx | 3 | 3 | ok |  |

## Reading the mock run

The `mock` provider echoes the source with a `[mt]` marker. It proves the harness: every
returned file and the SDLRPX pass the reimport byte checks. Its "clean" share is not a
quality figure. All drafts are clean except `xliff12/12-large.xlf`, whose target locale
writes decimals with a comma: the echoed `3000.5` is correctly reported as
`number-missing` / `number-extra`.

## Real model run

Not run yet: no Ollama on the build machine. To run it:

    ollama pull qwen2.5
    cargo run --release -p twofold-bench --bin agent-gate -- --provider ollama:qwen2.5 --report bench/agent-gate.md

An unreachable provider prints `skipped: ...` and exits 0. The Phase 3 gate number is the
real-model "zero tag or number QA errors" share.
