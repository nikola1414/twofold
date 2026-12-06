<!-- Split from translation-tool-plan.md. Owner: PM. -->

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
- **No Rust translation-tool core and no agent-native desktop translation tool exists** (checked December 2026). Correction (M-004, 2026-12-06): small XLIFF/SDLXLIFF MCP servers do exist (xliff-mcp-server, mcp-server-sdlxliff; see marketing/channels.md). They are file utilities, not a desktop workbench with TM, QA and lossless return. Never claim "first".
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


## 9. Business model (optional, decide later)

- **Free forever:** the desktop app plus CLI plus MCP (open source).
- **Paid:** a hosted team memory and glossary sync with an agency dashboard (€8–15 per seat per month), or a "Pro" bundle with priority format support. The plan works even if you never charge.
- **Grants:** EU open-source funds such as **NLnet / NGI Zero** have funded Rust projects of this kind (IronCalc had an NLnet grant). Check whether your country is eligible.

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

