# Prevod — Agent-Native Translation Workbench in Rust

**Plan v1 · December 2026**

> **Working name.** "Prevod" means "translation" in Serbian. Before you commit to it, check the name on GitHub, crates.io, npm, the domain, and the EU trademark database (EUIPO). Never put "Trados" or "memoQ" in the product name.

---

## 0. The pitch in one paragraph

Prevod is a fast, local-first, cross-platform translation workbench (a "CAT tool") with a Rust core. It opens the bilingual files translators get from agencies (XLIFF, Trados SDLXLIFF, memoQ MQXLIFF) and runs fuzzy translation-memory matching in milliseconds. It checks the work (tags, numbers, terminology). An AI agent can drive the whole thing through a small MCP interface: it pre-translates from *your* translation memory and glossary, then runs QA. The translator reviews and confirms each segment, and the file goes back to the agency and imports cleanly into Trados or memoQ.

**The one promise you must never break:** *the file you return imports cleanly into the agency's tool.* Everything in this plan protects that promise.

---

## 1. Why this, why now (what the research found)

- The open-source leader, **OmegaT**, is written in Java. **Trados**, the market leader, is expensive and its full desktop app is Windows-only.
- The AI-first tools are Python: **Supervertaler** (PyQt, about 470 MB Windows download, mostly a bridge into Trados) and **Folith** (long documents, no XLIFF, no MCP, fuzzy matching still on its roadmap).
- Translators already want agents in the loop. A Supervertaler user built an MCP bridge so Claude can work inside a Trados project. That is the bolt-on pattern, and it means the demand is real.
- Enterprise translation platforms (Smartling, Lokalise, DeepL) ship MCP servers, but none of them serves the **freelancer's desktop**.
- **No Rust translation-tool core and no agent-native desktop translation tool exists** (checked December 2026).
- Rust really helps here: fuzzy matching against a memory of 1–5 million segments is real computation, and translators feel the lag in Java and Python tools.

---

## 2. Who it's for: the narrow entry point (the "wedge")

### Primary user (version 1)
A **freelance translator** who:
- receives **bilingual packages from agencies** (Trados packages, memoQ handoff files, generic XLIFF),
- often works on **Mac or Linux**, where Trados doesn't run natively, or simply hates Trados's weight and price,
- has **years of translation memory (TMX)** they want to put to work,
- already uses AI (DeepL, ChatGPT) but copies and pastes it in clumsily.

### Why bilingual files are the entry point
Agencies have already turned the DOCX, IDML or HTML into XLIFF. If Prevod handles **bilingual files only** in version 1, you skip the hardest and slowest part of a translation tool: document format filters. You add those later.

### Not in scope for version 1 (write these on the wall)
- No document filters (DOCX, IDML, PPTX) of your own. Version 2 can use the Okapi Framework as a sidecar program.
- No team server or shared online memory.
- No machine-translation engine training.
- No project management, invoicing or translation-management features.

---

## 3. Product principles (the agent-native spec)

1. **The headless core comes first.** The GUI, CLI and MCP server are three clients of one command layer, with the same undo history.
2. **Patch the file, don't regenerate it.** Prevod never re-serializes a whole agency file. It splices changed `<target>` content back into the original bytes, and everything else stays byte-identical.
3. **Agents draft, humans confirm.** An agent can only write segments in the `draft` state. Only a human action sets `confirmed`. This rule is in the core, not just the UI.
4. **Provenance on every segment:** who wrote it (human, agent, a match from your memory, machine translation), which model, which prompt hash, and when.
5. **Local-first and private.** No telemetry by default. Text leaves the machine only after the user opts a project in to a named provider.
6. **A small tool surface.** About 7 MCP tools, not 200 (the lesson from Forma).
7. **Readable state.** The project file is TOML plus the original XLIFF files. Anyone can diff it.

---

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

---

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

---

## 6. Roadmap: phases with gates

Assumes 2–3 part-time developers using Claude Code. **Don't start a phase until the previous gate passes.**

### Phase 0 — Validate (weeks 0–2)
- [ ] Interview **15 translators**, through ProZ, r/TranslationStudies, LinkedIn and translator Facebook groups. Ask: which file types, which tools, what annoys them, what AI they use, would they switch for X.
- [ ] Collect **30+ real but non-confidential test packages**: ask for sample or test jobs, agency onboarding tests, or files they create themselves in their own Trados or memoQ.
- [ ] Recruit **5 "reimport testers"** who own Trados and memoQ licenses. They are your proof of the core promise.
- **Gate:** at least 8 of 15 say they'd try it, you have at least 20 corpus files across 3+ formats, and you have at least 3 reimport testers. Otherwise, re-scope or stop.

### Phase 1 — Lossless core (weeks 2–6)
- [ ] `prevod-core` data model, commands, undo log
- [ ] `prevod-xliff`: XLIFF 1.2 → SDLXLIFF → XLIFF 2.x → MQXLIFF, in that order
- [ ] `prevod-pkg`: SDLPPX unzip and SDLRPX build
- [ ] CLI: `inspect`, `qa` (tags and numbers only)
- [ ] Golden corpus CI: byte-identical round trip of unchanged files
- **Gate:** 100% byte-identical no-op round trip on the corpus, **and** reimport testers confirm that 10 edited files import cleanly into Trados and memoQ with states preserved.

### Phase 2 — Memory, glossary, full QA (weeks 6–10)
- [ ] TMX import/export, fuzzy engine, glossary lookup, the full QA set
- [ ] `bench/` against OmegaT on public corpora (for example the EU DGT translation memory, which is freely downloadable)
- **Gate:** the performance targets in §4.4 are met, and blind review shows fuzzy scores "feel right" to 3 translators compared with their usual tool.

### Phase 3 — Agent layer (weeks 10–13)
- [ ] MCP server (7 tools), pre-translate loop, provenance, cost guard, Ollama support
- [ ] `SKILL.md`, `llms.txt`, a GBNF grammar for tags
- [ ] Demo: Claude pre-translates a 2,000-word job from the user's memory, QA comes back clean, the human confirms, and the file reimports
- **Gate:** at least 95% of agent-drafted segments have zero tag or number errors on the corpus, and the reimport is clean.

### Phase 4 — Editor app (weeks 13–19)
- [ ] Tauri editor, keyboard flow, memory/glossary/QA panels, agent panel, spellcheck
- [ ] Installers: Windows (signed), macOS (signed and notarized), Linux (AppImage and Flatpak)
- **Gate:** 5 beta translators finish a **real paid job** end to end in Prevod.

### Phase 5 — Public beta (weeks 19–22)
- [ ] Launch (see §12) as v0.1
- [ ] Weekly releases, triage within 48 hours

### Version 2 (after launch)
Document filters through an Okapi sidecar (DOCX, IDML, PPTX, HTML, Markdown) · project-level memory and glossary sync (CRDT, peer-to-peer or self-hosted) · Wordfast and Déjà Vu formats · a voice/dictation mode · a team server (the paid tier).

---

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

## 9. Business model (optional, decide later)

- **Free forever:** the desktop app plus CLI plus MCP (open source).
- **Paid:** a hosted team memory and glossary sync with an agency dashboard (€8–15 per seat per month), or a "Pro" bundle with priority format support. The plan works even if you never charge.
- **Grants:** EU open-source funds such as **NLnet / NGI Zero** have funded Rust projects of this kind (IronCalc had an NLnet grant). Check whether your country is eligible.

---

## 10. Risk register

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| Returned file doesn't reimport | Medium | **Fatal** | Lossless patch writer, golden corpus, human reimport tests every release, auto-backup |
| Can't get real sample files | Medium | High | Testers create their own files in their own tools; agency test jobs; synthetic generators |
| Trados or memoQ change their format | Low/Med | Medium | Version detection, corpus per version, fast-release process |
| Translators distrust AI | High | Medium | AI is opt-in, drafts only, local model option, provenance, "you confirm everything" messaging |
| Fuzzy scores "feel wrong" | Medium | Medium | Calibrate against testers' tools; show the diff; make penalties configurable |
| Scope creep (filters, team server) | High | High | Non-goals in §2, phase gates |
| Look-alike AI-generated repos hurt credibility | High | Medium | Real testers, published benchmarks, test counts, honest changelog (see §12.6) |
| Burnout or exam periods | Medium | Medium | Phases are separable; no hard external deadlines before Phase 5 |

---

## 11. Kill or pivot criteria (decide before you start)

- **Phase 0:** fewer than 5 of 15 translators interested → pivot to a **CLI/MCP-only** tool for localization engineers (developer audience, easier).
- **Phase 1:** reimport can't be made reliable for SDLXLIFF after 6 weeks → drop Trados, focus on XLIFF 2.x and memoQ, and market to the OmegaT, Mac and Linux crowd.
- **3 months after launch:** fewer than 50 weekly active users → keep it as a portfolio project or a library (`prevod-xliff` and `prevod-tm` are valuable as crates alone).

---

## 12. Launch and promotion plan

### 12.1 Before launch (start in Phase 1, not at the end)
- **Build in public:** post weekly progress on X and Bluesky (#rustlang, #xl8, #translation), LinkedIn (translators live there) and a short dev log on dev.to or your own blog.
- **Start a waitlist** (a simple form) and link it everywhere. Aim for 300+ emails before launch.
- **Win your testers' trust first.** Your 5–15 beta translators become the people who vouch for you on launch day.
- Join the communities **4–6 weeks early** and contribute without promoting (answer questions about XLIFF, TMs, QA). Reddit and forums punish new accounts that only post their own project.

### 12.2 Assets you must have on launch day
- [ ] A README whose first screen shows a **GIF of the agent pre-translating, then QA turning green, then export**, plus a one-line install
- [ ] A **60–90 second demo video** (YouTube, and uploaded natively to X and LinkedIn)
- [ ] A docs site (mdBook) with a quick start, a "From Trados", "From memoQ" and "From OmegaT" guide each, an FAQ about privacy, and an AI explainer
- [ ] **Signed installers** for all three operating systems. Unsigned apps trigger security warnings that kill trust with non-developers.
- [ ] A **benchmarks page** with a reproducible script (Prevod vs OmegaT)
- [ ] A Discord or Matrix server, GitHub Discussions, and issue templates (bug, format request, "my file didn't reimport")
- [ ] 10+ issues labelled `good first issue` (new format checks, new QA rules)
- [ ] Listings in the MCP registries ready to submit (see the table)

### 12.3 Channels

**Developer and Rust channels** (for stars, contributors and credibility):

| Channel | What to post | Notes |
|---|---|---|
| **Hacker News** (Show HN) | "Show HN: Prevod – an open-source, agent-native translation tool in Rust" | Post a weekday at 8–10am US Eastern (14–16h Belgrade). Link the GitHub repo. Stay in the comments for 6+ hours. One try; don't repost the same week. |
| **r/rust** | Technical write-up: "Lossless XLIFF round-tripping and a 5M-segment fuzzy matcher in Rust" | r/rust likes the engineering story more than the product. Also mention it in the weekly "What's everyone working on" thread. |
| **This Week in Rust** | PR adding your blog post under the project updates section | Free and high reach in the Rust world |
| **r/opensource, r/coolgithubprojects** | Short demo GIF post | Low effort, steady stars |
| **r/LocalLLaMA** | "Fully local AI translation with Ollama + your own translation memory" | Lead with the local and privacy angle |
| **r/ClaudeAI, r/mcp** | Demo of Claude driving it through MCP | Show the workflow, not just a feature list |
| **MCP registries** | Official MCP Registry, Glama, mcpservers.org, Smithery, PulseMCP | Submit on launch day |
| **Awesome lists** | PRs to awesome-rust, awesome-mcp-servers, awesome-translation/localization lists | Only after v0.1 is usable |
| **Lobsters** | Link to the technical blog post | Invite-only; ask someone who has an account |
| **Product Hunt** | Launch a week *after* HN | Needs a supporter list ready; good for non-developer reach |

**Translator channels** (your actual users; be humble and helpful):

| Channel | What to post | Notes |
|---|---|---|
| **ProZ.com forums** (CAT tools section) | "I built a free, open-source CAT tool for Mac/Linux/Windows; looking for feedback" | Supervertaler announced its MCP here, so the audience exists. Disclose that you're the author. Answer every reply. |
| **r/TranslationStudies** | Feedback request plus the privacy/local angle | Read the rules first. Frame it as asking for feedback, not an ad. |
| **LinkedIn** | A personal post from you plus each beta tester's own post | Translators are very active there; tester posts are worth more than yours |
| **Translator Facebook groups** | Only where the rules allow tool posts | Ask the admins first |
| **TranslatorsCafe forums, OmegaT user groups** | "Mac/Linux, works with your TMX, open source" | Respect OmegaT: position Prevod as an AI-first sibling, not a rival |
| **Localization developers** (r/localization, the Locworld community) | The CLI and MCP angle: QA in CI | A second audience: developers who localize software |
| **Translation podcasts and YouTubers** | Offer a 15-minute demo | Later, once there are real users |

Avoid **r/translator**: it's for translation requests, not tool promotion.

### 12.4 Launch week sequence

| Day | Action |
|---|---|
| **Mon** | Release v0.1 and installers. Docs live. MCP registry submissions. Email the waitlist. |
| **Tue** | **Show HN** (morning US Eastern). Personal LinkedIn post. Testers post their own experience. |
| **Wed** | **r/rust** technical post plus blog post. This Week in Rust PR. ProZ forum post. |
| **Thu** | r/LocalLLaMA (local angle), r/ClaudeAI / r/mcp (agent demo). r/TranslationStudies feedback post. |
| **Fri** | r/opensource and r/coolgithubprojects. Collect feedback; ship a v0.1.1 fixing the top 3 issues. |
| **Next Tue** | **Product Hunt** launch. Post the changelog ("You asked, we shipped") everywhere. |

**Don't post everywhere on the same day.** Staggering lets you fix bugs between waves, and every wave sees a better product.

### 12.5 Post templates

**Show HN**
> Show HN: Prevod – open-source, agent-native translation tool (Rust)
>
> Hi HN, I built Prevod, a translation workbench for professional translators. It opens the bilingual files agencies send (XLIFF, Trados SDLXLIFF, memoQ), does fuzzy translation-memory matching (about 15 ms at 1M segments), runs QA, and returns files that reimport cleanly. An AI agent can drive it over MCP: it pre-translates from *your* memory and glossary, but it can only write drafts; the human confirms every segment. Everything runs locally by default (Ollama works). The hardest part was lossless round-tripping: we patch the original bytes instead of regenerating the file. Benchmarks vs OmegaT and the test corpus are in the repo. I'd love feedback, especially from translators and anyone who has fought with XLIFF.

**r/rust**
> Title: Lossless XLIFF round-tripping + a 5M-segment fuzzy matcher: lessons from building a translation tool in Rust
> Body: the problem (agency files must reimport exactly) → the byte-span patching design → trigram retrieval and word-level Levenshtein scoring → benchmark table → what was hard (input methods in Tauri, SDLXLIFF quirks) → repo link plus "good first issues".

**ProZ / r/TranslationStudies**
> Title: I built a free, open-source CAT tool that runs on Mac/Linux/Windows; would love your honest feedback
> Body: who you are, why you built it, what it does today (file types, TM, QA), **what it doesn't do yet** (no DOCX filters), the privacy stance (local, no account, AI opt-in), how to report a file that doesn't reimport, and a thank-you. No hype words.

### 12.6 Credibility rules (2026 is full of AI-generated look-alike repos)
- Show **real people** using it: tester quotes with permission.
- Publish **test counts, corpus size and reimport results** in the README.
- Keep an honest "Limitations" section near the top.
- Never use bought stars, upvote rings or sock-puppet accounts. Communities detect them and ban permanently.
- Always say "I built this". Disclosed self-promotion is accepted; hidden promotion gets removed.

### 12.7 After launch
- Weekly release notes posted to GitHub, Discord and LinkedIn
- A monthly technical blog post (r/rust and This Week in Rust each time)
- A "File of the week": fix a format edge case a user reported and credit them publicly
- Talk proposals: a Rust meetup or conference talk, and a translation-conference demo (ATA and similar events)

### 12.8 Metrics that matter (stars come second)
- **Weekly active translators** (opt-in ping or download proxies)
- **Files exported** and **reimport failures reported** (target: below 0.5%)
- Jobs completed end to end by beta users
- Contributors with merged PRs
- GitHub stars and registry installs (vanity, but useful for grants)

---

## 13. First 12 weeks at a glance

| Week | Focus | Done when |
|---|---|---|
| 1 | Interviews 1–8, corpus requests, repo setup, AGENTS.md | 8 interviews logged |
| 2 | Interviews 9–15, corpus at 20+ files, recruit reimport testers | Phase 0 gate |
| 3 | Core data model, XLIFF 1.2 lossless reader/patcher | Byte-identical no-op round trip on 1.2 |
| 4 | SDLXLIFF plus SDLPPX packages | Testers reimport 3 files |
| 5 | XLIFF 2.x, MQXLIFF | All corpus files round-trip |
| 6 | CLI `inspect`/`qa`, CI matrix, fuzzing | Phase 1 gate |
| 7 | TMX import, SQLite store, trigram index | 1M-segment import under 45 s |
| 8 | Scorer, penalties, diff, match bands | Lookup targets met |
| 9 | Glossary (TBX), full QA set | QA unit tests green |
| 10 | Benchmarks vs OmegaT, calibration with testers | Phase 2 gate |
| 11 | MCP server, provenance, transactions/undo | Claude completes the demo job |
| 12 | Pre-translate loop, Ollama, SKILL.md, cost guard | Phase 3 gate in progress |

---

## 14. Sources (from the research, December 2026)
- OmegaT (Java, open-source leader): https://en.wikipedia.org/wiki/OmegaT
- Trados being Windows-only for the full desktop app: https://www.tomedes.com/translator-hub/cat-tools
- Supervertaler (Python AI translation workbench): https://pypi.org/project/supervertaler/
- Supervertaler MCP for Trados (ProZ): https://bos.proz.com/forum/supervertaler/383878.html
- Folith: https://github.com/xueyang-dev/Folith
- Smartling MCP: https://www.smartling.com/blog/meet-smartlings-mcp-server
- DeepL for agents: https://www.deepl.com/ar/ai-agents
- IronCalc NLnet grant (funding precedent): https://nlnet.nl/project/IronCalc/
- Forma (agent-native design reference): https://github.com/wrong-nebula/forma
