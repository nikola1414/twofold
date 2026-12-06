# Prevod

A free, open-source translation workbench for freelance translators. Rust core, runs on Mac, Linux and Windows.

Prevod opens the bilingual files agencies send (XLIFF, Trados SDLXLIFF, memoQ MQXLIFF), matches against your own translation memory, checks tags and numbers, and returns files that import cleanly back into the agency's tool. An AI agent can help over MCP, but it can only write drafts: you confirm every segment.

> Status: early development, not usable yet. Nothing below is released; this README describes what is being built.

[GIF PLACEHOLDER: agent pre-translates -> QA turns green -> export. Add when Phase 3 demo exists.]

```
[INSTALL PLACEHOLDER: one-line install, added at first release]
```

## Limitations (read this first)

- **Early development, not usable yet.** [WORKING TODAY - from PM, list only features merged to main]
- **Bilingual files only.** No Word, InDesign or PowerPoint filters of its own. It works with files an agency has already prepared.
- **No team features.** No shared server, project management or invoicing.
- **Reimport is the promise, and it will be tested with real Trados and memoQ users, not assumed.** If a file you return does not import cleanly, that is the most important bug we can get. Please report it (template: "my file didn't reimport").

## What it is designed to do

- **Lossless round trip.** Prevod patches only the translations you change into the original file. Everything else stays byte-for-byte identical.
- **Your translation memory.** Import TMX; fuzzy matches from your own work. [BENCHMARK - not measured yet]
- **QA.** Tag mismatches and order, number mismatches (including 1,000.5 vs 1.000,5); more checks planned.
- **Agents draft, humans confirm.** Anything an AI writes is stored as a draft with its provenance (which model, when). Only a human action confirms a segment. This rule lives in the core, not just the UI.
- **CLI and MCP.** `prevod inspect` and `prevod qa` work from the terminal and in CI; the same commands are exposed to AI agents through a small MCP server.

## Privacy

- Runs locally. No account.
- No telemetry by default.
- Text leaves your machine only if you turn on an AI provider for a project, and you choose which. Local models (Ollama) are supported.

## Testing

- Tests: [TEST COUNT - from PM]
- Corpus: [CORPUS SIZE AND FORMATS - from PM]
- Reimport results from human testers: [REIMPORT RESULTS - not measured yet]

## Supported formats

| Format | Status |
|---|---|
| XLIFF 1.2 | [STATUS - from PM] |
| Trados SDLXLIFF / SDLPPX packages | [STATUS - from PM] |
| XLIFF 2.x | [STATUS - from PM] |
| memoQ MQXLIFF | [STATUS - from PM] |

## Contributing

Issues labelled `good first issue` are a good start (new QA checks, format edge cases). Found a file that does not round-trip? Open an issue with a non-confidential sample. Never attach client material.

## License

Apache-2.0.

Not affiliated with RWS (Trados) or memoQ. Those names are trademarks of their owners.
