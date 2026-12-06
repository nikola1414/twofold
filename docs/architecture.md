# Prevod - Architecture

<!-- Split from translation-tool-plan.md (sections 4, 5, 7, 8). Owner: PM; coder proposes changes via PM. -->

## 4. Architecture

### 4.1 Crate layout (a Cargo workspace)

```
prevod/
├── crates/
│   ├── prevod-core     # data model, commands, transactions, undo log, provenance
│   ├── prevod-xliff    # XLIFF 1.2 / 2.x, SDLXLIFF, MQXLIFF: lossless read/patch
│   ├── prevod-pkg      # package unzip/rezip (SDLPPX → SDLRPX, memoQ handoff files)
│   ├── prevod-tm       # TMX import/export, SQLite storage, fuzzy index + scorer
│   ├── prevod-term     # TBX / CSV glossary, stemming-aware term lookup
│   ├── prevod-qa       # QA checks (tags, numbers, terms, punctuation, length…)
│   ├── prevod-mt       # provider trait: DeepL, OpenAI-compatible, Ollama (local)
│   ├── prevod-cli      # `prevod` binary
│   ├── prevod-mcp      # MCP server (stdio + local HTTP)
│   └── prevod-app      # Tauri desktop app (editor UI)
├── corpus/             # golden test files (see §7), git-lfs, NOT customer data
├── bench/              # reproducible benchmarks vs OmegaT
├── docs/  SKILL.md  llms.txt  AGENTS.md
```

### 4.2 Data model (simplified)

```
Project { id, name, src_lang, tgt_lang, files[], tms[], termbases[], settings }
File    { path, format: Xliff12|Xliff2|SdlXliff|MqXliff, units[] }
Unit    { id, segments[], notes[], context: {prev_id, next_id, structure_info} }
Segment { id, source: RichText, target: RichText, state, provenance[], locked }
RichText = Vec<Run>   where Run = Text(String) | Tag{ id, kind: Open|Close|Standalone, original_xml: Bytes }
State   = New | Draft | Translated | Confirmed | Rejected   (map 1:1 to each format's own states)
```

**Inline tags are opaque.** The UI and agents see `{1}…{/1}`. The original XML bytes are kept untouched and written back as-is. A tag mismatch is a **blocking** QA error.

### 4.3 The lossless writer (the most important code in the project)

1. Parse with `quick-xml` in streaming mode and record the **byte span** of every `<target>` (and SDLXLIFF `<mrk mtype="seg">` / segment-state attributes).
2. Keep the original file bytes in memory.
3. On save, rebuild the file as `original[0..span1.start] + new_target1 + original[span1.end..span2.start] + …`.
4. **Invariant test:** opening and saving an unchanged file gives a **byte-identical** result. CI runs this on every corpus file and every commit.
5. Changing one segment changes only that segment's span, plus the state attribute and the date and user fields. CI checks this with a structured XML diff.

### 4.4 Translation memory and fuzzy matching

- **Storage:** SQLite (`rusqlite`). Each entry holds source, target, both languages, metadata (client, domain, date), and normalized forms.
- **Tokenizing:** words via `unicode-segmentation`; Chinese, Japanese and Korean by characters. Numbers and tags become placeholders.
- **Finding candidates:** an inverted index of character trigrams over normalized source text gives the top 50 candidates. (If that's too slow at 5M entries, switch to `tantivy`.)
- **Scoring:** word-level Levenshtein distance, normalized to the familiar 0–100% scale. Penalties: tag difference −1%, number difference −1%, case or punctuation only −1%. Show a **word diff** in the UI.
- **Match bands:** 101% (exact match with the same context), 100%, 95–99, 85–94, 75–84, and nothing shown below 75 by default.
- **Performance targets (the benchmark gate):**

| Memory size | Import TMX | Lookup p50 | Lookup p95 |
|---|---|---|---|
| 100k segments | < 5 s | < 5 ms | < 15 ms |
| 1M segments | < 45 s | < 15 ms | < 40 ms |
| 5M segments | < 4 min | < 40 ms | < 120 ms |

Measure the same workloads in OmegaT and publish both sets of numbers, with the script, in `bench/`.

### 4.5 Terminology
- Import TBX (v2 and v3) and CSV. Match terms by stem (`rust-stemmers`, about 18 languages), falling back to exact match.
- **Forbidden terms** are flagged as errors in QA.

### 4.6 QA checks (version 1 set)
Tag mismatch or order (**blocker**) · number mismatch, including locale formats like 1,000.5 vs 1.000,5 · missing term or forbidden term · untranslated segment · target same as source · double spaces and leading/trailing whitespace · end punctuation mismatch · length limit (if the file defines one) · inconsistent translations (same source, different targets) · spelling via Hunspell dictionaries (`spellbook` crate).

Every check is a pure function: `check(segment, ctx) -> Vec<Issue{code, severity, span, message, suggestion}>`. That makes them easy to test and easy for an agent to call.

### 4.7 AI and machine translation
- The provider trait supports DeepL, any OpenAI-compatible endpoint (OpenAI, OpenRouter, vLLM) and **Ollama for fully local use**.
- **The agent pre-translate loop:** for each segment, gather the top 3 memory matches, the glossary hits, neighbouring segments and the project style notes, then ask for a translation. Run QA on the result and store it as `draft` with provenance.
- **Never overwrite** confirmed or locked segments. Never translate 100% or 101% matches (they come from the memory).
- **Cost guard:** show the token and character estimate before a batch runs.

### 4.8 The desktop app (Tauri)
Use **Tauri with a web UI**, not egui or GPUI. The reason: translators need flawless text input, which means input methods for Chinese, Japanese and Korean, right-to-left scripts, system spellcheck and accessibility. Web text fields handle all of that today; native Rust UI kits still struggle with input methods.

Screens for version 1: the project list · the two-column segment editor (source | target, state, match %) · the memory and glossary side panel with word diff · the QA panel · the agent panel (run pre-translate, watch progress, accept or reject drafts in bulk).

Keyboard first: confirm and go to next (Ctrl+Enter), insert match N (Ctrl+N), copy source, insert tag, next issue.


## 5. Agent surface (MCP and CLI)

### 5.1 MCP tools (keep it to these 7)

| Tool | Purpose |
|---|---|
| `project_open(path)` | Open a package, XLIFF file or project; returns a summary (files, segment counts by state, languages) |
| `segments_query(filter, page)` | List segments by state, match %, QA issue or text search; paginated and compact |
| `tm_lookup(text or segment_id)` | Memory matches plus glossary hits with scores and diffs |
| `segments_write(tx: [{id, target, note?}])` | **One transaction**, always written as `draft`; returns new QA issues for those segments |
| `qa_run(scope)` | Runs QA and returns issues grouped by code |
| `undo(tx_id)` | Rolls back an agent transaction |
| `export(dest)` | Writes the return package. **Refuses** while blocking QA issues exist, unless `force` is set |

**Resources:** `prevod://project/summary` and `prevod://styleguide` (the user's notes). Ship a GBNF grammar for the inline-tag syntax so models can be forced to produce valid tags.

### 5.2 CLI (also what agents with a shell will use)
```
prevod inspect job.sdlppx            # what's inside, states, word counts
prevod qa job.sdlxliff --json        # QA report
prevod tm import big.tmx --name client-x
prevod tm lookup "Press the button" --tm client-x
prevod pretranslate job.sdlppx --tm client-x --term glossary.tbx --provider ollama:qwen
prevod export job.sdlppx --out job.sdlrpx
prevod mcp                           # start MCP server on stdio
```

### 5.3 Docs written for agents
`SKILL.md` (the workflow: open → query → lookup → write drafts → QA → hand back to the human), `llms.txt`, and `AGENTS.md` for contributors' agents.


## 7. Testing strategy (how to make it foolproof)

1. **Golden corpus** (`corpus/`): real-world files plus synthetic hard cases (nested tags, empty segments, locked segments, comments, bidirectional text, CJK, emoji, 10k-segment files). Every bug report adds a file.
2. **Round-trip invariants** in CI on Windows, macOS and Linux: an unchanged file comes back byte-identical, and an edited file changes only its own spans.
3. **Property tests** (`proptest`): random segment text with random tags → write → read gives the same thing back; tag balance is always kept.
4. **Fuzzing** (`cargo fuzz`) on every parser. Agency files can be malformed, and Prevod must never crash or corrupt them.
5. **Reimport checks by humans** before every release: testers run a checklist in Trados and memoQ.
6. **Benchmarks** in CI with fail-on-regression thresholds.
7. **Backups:** before any write, keep a timestamped copy of the original file. Never delete it automatically. The user can always restore the original.

---

## 8. Privacy, security and legal

- Translators work under NDAs. Make local-first the **headline feature**: no telemetry, no account, no cloud by default.
- Store API keys in the OS keychain (`keyring` crate), never in project files.
- Each project's AI setting is shown in the title bar: "Local only" / "Sends text to: DeepL".
- **License:** Apache-2.0 for the core crates, so others can embed it; this also builds goodwill and plugin authors. Keep a possible paid team server as a separate product.
- **Interoperability:** reading and writing other tools' file formats is common industry practice, but you aren't getting legal advice from this plan, so get a quick check if you ever take investment. Never ship any vendor's SDK code or files.
- Don't use competitor trademarks in the product name, logo or domain. "Opens Trados packages" is fine as a factual description.

---

