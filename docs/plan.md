# Twofold - Plan

<!-- Split from translation-tool-plan.md. Remaining work is in TASKS.md. -->

## 6. Roadmap

Built by the owner with one Claude Code session. No external gates before release: ship, promote, and let usage decide.

### Done (v0.1 code)
- [x] Lossless core: XLIFF 1.2, SDLXLIFF, XLIFF 2.x, MQXLIFF, SDLPPX/SDLRPX, byte-identical no-op round trip on the corpus
- [x] Memory (TMX, tantivy retrieval, fuzzy scoring), glossary (TBX/CSV), full QA set, spelling
- [x] Agent layer: MCP server, pre-translate (Ollama, OpenAI-compatible, DeepL), cost guard, SKILL.md, llms.txt, GBNF
- [x] Tauri editor app, panels, project list, privacy indicator; unsigned release builds; bench regression in CI

### Before release
See TASKS.md "Remaining".

### After release
- [ ] Promote on GitHub (see docs/marketing.md)
- [ ] Fix what users report; reimport and fuzzy-score feedback comes from real users, not a pre-release gate

---

## 10. Risk register

| Risk | Likelihood | Impact | Mitigation |
|---|---|---|---|
| Returned file doesn't reimport | Medium | **Fatal** | Lossless patch writer, golden corpus, user reimport reports, auto-backup |
| Can't get real sample files | Medium | High | Public openly licensed samples (credited in corpus/real/CREDITS.md); synthetic generators |
| Trados or memoQ change their format | Low/Med | Medium | Version detection, corpus per version, fast-release process |
| Translators distrust AI | High | Medium | AI is opt-in, drafts only, local model option, provenance, "you confirm everything" messaging |
| Fuzzy scores "feel wrong" | Medium | Medium | Calibrate from user feedback; show the diff; make penalties configurable |
| Scope creep (filters, team server) | High | High | Non-goals in §2 |
| Look-alike AI-generated repos hurt credibility | High | Medium | Published benchmarks, test counts, honest changelog (see §12.6) |
| Burnout or exam periods | Medium | Medium | Phases are separable; no hard external deadlines |

---

## 11. Kill or pivot criteria

- **3 months after launch:** fewer than 50 weekly active users -> keep it as a portfolio project or a library (`twofold-xliff` and `twofold-tm` are valuable as crates alone).
- **Reimport reports:** if users report SDLXLIFF reimport failures that cannot be fixed, drop Trados and focus on XLIFF 2.x and memoQ.
