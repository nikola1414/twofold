# M-007 Grant research

Researched 2026-12-06 with web search. Nothing was submitted. Verify every deadline on the funder's own site before relying on it.

## Summary

| Fund | Fits Twofold? | Serbia-based individual eligible? | Next deadline | Amount |
|---|---|---|---|---|
| NLnet NGI Zero Commons Fund / Core | Would have, but it is closed | Was eligible | None: final Commons call closed 2026-06-01; Core ends Dec 2026, no more calls | - |
| NLnet successor calls (Restack, CodeSupply) | Unclear, read each call's scope | Likely (EU + Horizon Europe associated countries, Serbia is associated) | Last one closed 2026-11-03; next probably early January 2027 (inference, unconfirmed) | about 5,000-50,000 EUR |
| Sovereign Tech Fund (Germany) | Weak now: funds existing, widely used open infrastructure. Revisit if `twofold-xliff` becomes a dependency others use | Yes, says "worldwide" | Check site | Varies |
| Prototype Fund (Germany) | Good topic fit | Probably no: reports say applicants must pay taxes in Germany | Yearly, autumn | Varies |
| Prototype Fund (Switzerland) | Good topic fit | No: needs a Swiss work permit | Yearly | Up to CHF 50,000 |

Recommendation: target the next NLnet call (expected January 2027, confirm). By then the lossless XLIFF core should be public, which makes the proposal stronger. Owner action: see TASKS.md "After release".

## Eligibility notes
- Serbia is fully associated to Horizon Europe (agreement signed December 2021), so Serbian applicants are treated like EU ones in Horizon-funded calls. Source: https://research-and-innovation.ec.europa.eu/strategy/strategy-2020-2024/europe-world/international-cooperation/association-horizon-europe/serbia_en
- NLnet funds individuals as well as organisations. The money is paid against finished milestones, not up front.
- No double funding: Sovereign Tech Fund excludes work already paid for by other public funds. Source: https://www.sovereigntechfund.de/programs/applications

## Application outline (NLnet style), drafted from docs/idea.md and docs/architecture.md

**Project name:** [NAME - owner decision pending, working name Twofold]

**Abstract (about 1,200 characters):**
Twofold is an open-source, local-first translation workbench with a Rust core for professional translators. Freelancers receive bilingual files (XLIFF, Trados SDLXLIFF, memoQ MQXLIFF) from agencies and must return them so they import cleanly into the agency's tool. Existing open tools are Java (OmegaT) or Python; the market leader is proprietary and its full desktop app runs only on Windows. Twofold patches translated text into the original file bytes instead of regenerating the file, so everything else stays byte-identical. It adds fast fuzzy translation-memory matching, terminology and QA checks, and a small MCP interface so an AI agent can draft translations from the translator's own memory. Agents can only write drafts; a human confirms every segment. Data stays on the user's machine unless they opt in to a named provider. The parsing and patching libraries are published as reusable crates.

**Relevant prior work:** [OWNER BACKGROUND - to fill]. Repository: [REPO URL - not created yet].

**Requested amount:** [AMOUNT - owner decides; NLnet range about 5,000-50,000 EUR]

**Budget by milestone (sketch, to be costed by owner):**
1. Lossless XLIFF 1.2 and SDLXLIFF reader/patch writer, synthetic corpus, byte-identical round-trip tests.
2. SDLPPX/SDLRPX package support; XLIFF 2.x and MQXLIFF.
3. TMX import, fuzzy matching engine, reproducible benchmark against OmegaT on a public corpus (EU DGT-TM).
4. QA checks (tags, numbers, terminology) in CLI and as a library.
5. MCP server with draft-only agent writes and provenance; local model support (Ollama).
6. Documentation, accessibility review and security review (NLnet offers these as services).

**Comparison with existing efforts:** OmegaT (Java, open source, mature; we interoperate, not compete); Supervertaler (Python, mostly a bridge into Trados); existing XLIFF/SDLXLIFF MCP servers (xliff-mcp-server, mcp-server-sdlxliff) parse files but are not a translator's workbench with lossless round-trip guarantees. No claims of being the first.

**Technical challenges:** byte-exact round-tripping across vendor XLIFF dialects; fuzzy matching speed at millions of segments [BENCHMARK - not measured yet]; enforcing "agents draft, humans confirm" in the core.

**Ecosystem and openness:** Apache-2.0; reusable crates; no telemetry; works with free local models; engagement plan in docs/marketing.md (translator forums, Rust community).

## Sources
- NGI Zero Commons Fund final call: https://nlnet.nl/commonsfund/index.html
- NLnet call schedule change and 2026-11-03 deadline: https://nlnet.nl/news/2026/20260903-call.html , https://nlnet.nl/news/2026/20260803-phaseshift.html
- Sovereign Tech Fund: https://www.sovereigntechfund.de/programs/applications , https://sovereign.tech/programs/fund
- Prototype Fund DE: https://prototypefund.de/en/apply
- Prototype Fund CH: https://prototypefund.opendata.ch/bewerbung/auswahlkriterien/
- IronCalc NLnet precedent: https://nlnet.nl/project/IronCalc/
