# Twofold

A free, open-source translation workbench for freelance translators. Rust core, runs on Mac, Linux and Windows.

Twofold opens the bilingual files agencies send (XLIFF, Trados SDLXLIFF, memoQ MQXLIFF), matches against your own translation memory, checks tags and numbers, and returns files that import cleanly back into the agency's tool. An AI agent can help over MCP, but it can only write drafts: you confirm every segment.

> Status: early development, not usable for real jobs yet. The file core works and is tested on synthetic files, but returned files have not yet been verified by importing them into real Trados or memoQ. Nothing is released.

[GIF PLACEHOLDER: agent pre-translates -> QA turns green -> export. Add when Phase 3 demo exists.]

```
[INSTALL PLACEHOLDER: one-line install, added at first release]
```

## Limitations (read this first)

- **Early development, not usable for real jobs yet.** Working today: reading and writing XLIFF 1.2, XLIFF 2.0/2.1, Trados SDLXLIFF, memoQ MQXLIFF, and building a Trados return package (SDLRPX) from an SDLPPX package; the `twofold inspect` and `twofold qa` (tags and numbers) commands. No editor app, translation memory or AI features yet.
- **Bilingual files only.** No Word, InDesign or PowerPoint filters of its own. It works with files an agency has already prepared.
- **No team features.** No shared server, project management or invoicing.
- **Reimport is the promise, and it is not verified yet.** Byte-level tests pass, but no file has yet been imported into real Trados or memoQ by a tester. Until that happens, do not use Twofold on client work. If a file you return does not import cleanly, that is the most important bug we can get. Please report it (template: "my file didn't reimport").

## What it is designed to do

- **Lossless round trip.** Twofold patches only the translations you change into the original file. Everything else stays byte-for-byte identical.
- **Your translation memory.** Import TMX; fuzzy matches from your own work. [BENCHMARK - not measured yet]
- **QA.** Tag mismatches and order, number mismatches (including 1,000.5 vs 1.000,5); more checks planned.
- **Agents draft, humans confirm.** Anything an AI writes is stored as a draft with its provenance (which model, when). Only a human action confirms a segment. This rule lives in the core, not just the UI.
- **CLI and MCP.** `twofold inspect` and `twofold qa` work from the terminal and in CI; the same commands are exposed to AI agents through a small MCP server.

## Privacy

- Runs locally. No account.
- No telemetry by default.
- Text leaves your machine only if you turn on an AI provider for a project, and you choose which. Local models (Ollama) are supported.

## Testing

- 44 automated tests pass (`cargo test --all`, as of 2026-12-06), including property-based round-trip tests.
- Test corpus: 25 synthetic files across XLIFF 1.2, XLIFF 2, SDLXLIFF and MQXLIFF, plus one SDLPPX package. No client files.
- Unchanged files are saved back byte-identical, and editing a segment changes only that segment and its status.
- Reimport into real Trados and memoQ: **not verified yet** (testers being recruited).

## Supported formats

| Format | Status |
|---|---|
| XLIFF 1.2 | Reads and writes; reimport not verified |
| Trados SDLXLIFF; SDLPPX -> SDLRPX | Reads and writes; reimport not verified |
| XLIFF 2.0 / 2.1 | Reads and writes; reimport not verified |
| memoQ MQXLIFF (single files) | Reads and writes; reimport not verified |

## Contributing

Issues labelled `good first issue` are a good start (new QA checks, format edge cases). Found a file that does not round-trip? Open an issue with a non-confidential sample. Never attach client material.

## License

Apache-2.0.

Not affiliated with RWS (Trados) or memoQ. Those names are trademarks of their owners.
