# Prevod - Plan

<!-- Split from translation-tool-plan.md (sections 6, 10, 11, 13). Live task tracking is in TASKS.md. -->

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

