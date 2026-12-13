# Twofold

A free, open-source translation workbench for freelance translators. Rust core, runs on Windows, macOS and Linux.

Twofold opens the bilingual files agencies send (XLIFF 1.2, XLIFF 2.0/2.1, Trados SDLXLIFF/SDLPPX, memoQ MQXLIFF), shows source and target side by side with translation memory matches, glossary hits and QA checks, and patches only your changed translations back into the original file. An AI agent can pre-translate and check the work, but it can only write drafts: only you confirm a segment.

![Twofold: open an SDLXLIFF, AI drafts, QA catches a number error, confirm, save](docs/demo.gif)

<sub>Demo animation of the real editor layout with a fictional file.</sub>

> Status: v0.1, early release. The editor, CLI and MCP server work and are tested on synthetic files plus 19 public files made by real Trados, memoQ and Matecat (corpus/real/). **Returned files have not yet been verified by importing them into real Trados or memoQ, so do not use Twofold on client work yet.**

## Limitations (read this first)

- **Reimport is not verified.** Byte-level and round-trip tests pass on synthetic files and on public files made by real Trados and memoQ, but no file has been imported back into real Trados or memoQ yet. If you can test this, please open a "my file didn't reimport" issue either way. The promise "the file you return imports cleanly" is tested, not yet proven.
- **Installers are unsigned.** Windows SmartScreen and macOS Gatekeeper warn on first run. See "Install" below for how to open them.
- **Not tried by real translators yet.** Feedback from real jobs is very welcome.
- **AI drafts need checking.** With a small local model (qwen2.5-coder 3B) 16.3% of 1021 drafted segments had zero tag or number QA errors; most failures were numbers left in source format (6000.5 instead of 6000,5 for Serbian), which QA flags. Every returned file stayed well-formed and reimport byte checks were clean (bench/agent-gate.md). Larger models should do better; not measured yet. Drafts are always `draft`, never `confirmed`.
- **Bilingual files only.** No Word, InDesign or PowerPoint filters of its own; it works with files an agency has already prepared.
- **Settings are a JSON file.** There is no settings screen: translation memory, glossary, provider and dictionary are named in a `twofold.json` next to the file you open (see below).
- **No team features.** No shared server, project management or invoicing.

## Install

Download the installer for your system from the GitHub Releases page. The builds are not code-signed, so your system warns the first time:

- **Windows:** SmartScreen says "Windows protected your PC". Click **More info**, then **Run anyway**.
- **macOS:** Gatekeeper says the app "cannot be opened". Right-click (or Control-click) the app, choose **Open**, then **Open** again. On newer macOS: System Settings, Privacy & Security, **Open Anyway**.
- **Linux:** make the AppImage executable (`chmod +x Twofold*.AppImage`) and run it.

## What works today

### Files

| Format | Status |
|---|---|
| XLIFF 1.2 | Reads and writes; reimport not verified |
| XLIFF 2.0 / 2.1 | Reads and writes; reimport not verified |
| Trados SDLXLIFF; SDLPPX package to SDLRPX return package | Reads and writes; reimport not verified |
| memoQ MQXLIFF (single files, not handoff packages) | Reads and writes; reimport not verified |

Saving splices the changed `<target>` content into the original bytes; everything else in the file stays byte-identical. Saving over a single file backs it up first; a package is written as a new `.sdlrpx` next to it with only the changed files replaced.

### Desktop editor

A Tauri 2 app (`app/`). Described in words, since there are no screenshots yet:

- **Editor.** Two columns, source and target, with a state and match percentage per segment. Inline tags show as `{1}`, `{/1}`, `{1/}`. Locked segments cannot be edited.
- **Keys.** `Ctrl+Enter` confirm and go to the next segment, `Ctrl+Insert` copy the source, `Ctrl+T` insert the next tag, `Ctrl+Shift+Z` undo, `Ctrl+S` save, `Ctrl+1..5` insert a memory match, `F8` jump to the next segment with a QA issue.
- **Side panels for the current segment.**
  - Memory: the top 5 matches with score and a word diff.
  - Glossary: hits, with forbidden terms marked.
  - QA: issues for that segment.
- **Agent panel.** "Pretranslate" first shows the cost estimate (provider, segments, characters, tokens, how many come from the memory, and whether text leaves your machine). Only then can you run it. Results arrive as drafts that you accept (which confirms them) or reject, one by one or in bulk. Reject restores what was there before. All of it is undoable.
- **Recent projects.** Starting the app without a file shows recent projects with format and progress by state.

Project settings, in `twofold.json` in the folder of the opened file (paths relative to that folder; all keys optional):

```json
{
  "tm": "memory.sqlite",
  "glossary": "terms.tbx",
  "provider": "ollama:qwen2.5",
  "endpoint": null,
  "styleguide": "notes.md",
  "dictionary": "sr_RS.dic"
}
```

### Translation memory, glossary and QA

- **Memory.** SQLite storage, TMX 1.4b import and export (UTF-8 and UTF-16), fuzzy scoring 0 to 100 with penalties for tags, numbers and case or punctuation, 101 for an exact match with the same neighbours, and a word diff. `bench/results.md` has the synthetic benchmark numbers.
- **Glossary.** TBX v2/v3 and CSV, matched by stem with an exact-form fallback, forbidden terms supported.
- **QA checks.** Untranslated, tags (missing, extra, nested wrongly, order), numbers (with the decimal convention of the target language), same as source, spaces, end punctuation, glossary terms (missing and forbidden), inconsistent translations of the same source, length limits set in the file, and spelling when you supply a Hunspell dictionary (none ship with Twofold). Tag problems and forbidden terms are blockers.

### Command line

```
twofold inspect <file> [--json]
twofold qa <file> [--term <glossary>] [--dict <hunspell.dic>] [--json]
twofold tm import <file.tmx> --name <tm>
twofold tm lookup "<text>" --tm <tm> [--src <lang> --tgt <lang>] [--json]
twofold tm export --tm <tm> [-o <file.tmx>]
twofold pretranslate <file|package.sdlppx> --provider <ollama:model|openai:model> --out <file|return.sdlrpx> [--dry-run] ...
twofold mt set-key        # stores the API key in the OS keychain
twofold mcp [--tm <tm>] [--term <glossary>] [--styleguide <notes.md>]
```

`twofold pretranslate --dry-run` and the editor's estimate send nothing. Text leaves your machine only for a provider you name (`ollama:` runs locally; `openai:` or any OpenAI-compatible `--endpoint` does not).

### MCP server for agents

`twofold mcp` serves seven tools over stdio: `project_open`, `segments_query`, `tm_lookup`, `segments_write`, `qa_run`, `undo` and `export`. Every agent write is one transaction, always a draft, and is refused for locked or confirmed segments. Export refuses while blocking QA issues exist unless told otherwise.

## Crates

- `twofold-core`: data model (Project, File, Unit, Segment, RichText/Run, State, Provenance) and the command/transaction layer with undo
- `twofold-xliff`: streaming reader and lossless patch writer for XLIFF 1.2, XLIFF 2.x, SDLXLIFF and MQXLIFF
- `twofold-pkg`: SDLPPX unzip and SDLRPX rebuild with timestamped backups
- `twofold-project`: opens a file or package into a project and saves it back
- `twofold-qa`: the QA checks
- `twofold-tm`: translation memory storage, TMX, scoring
- `twofold-term`: glossary (TBX, CSV) and term lookup
- `twofold-mt`: pretranslate job and providers (Ollama, OpenAI-compatible), API key from the OS keychain
- `twofold-mcp`: the MCP server
- `twofold-app`: the editor's commands, free of any UI so they are tested on every CI run
- `twofold-cli`: the `twofold` command

## Build and test

Requires Rust (edition 2024).

```sh
cargo test --all
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
```

Run the editor from source (Windows 10/11 already have WebView2; Linux needs the WebKitGTK 4.1 development packages):

```sh
cd app
cargo run -- path/to/file.sdlxliff
```

## Build installers locally

The desktop app (`app/`, Tauri 2) is outside the Cargo workspace. Node (for `npx`) and Rust are required. Linux also needs `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf`; Windows needs WebView2 (already on Windows 10/11).

```sh
cd app
npx @tauri-apps/cli@2 build --bundles nsis      # Windows: nsis, msi
npx @tauri-apps/cli@2 build --bundles dmg       # macOS
npx @tauri-apps/cli@2 build --bundles appimage  # Linux
```

Installers land in `app/target/release/bundle/`. They are unsigned. The CLI alone: `cargo build --release -p twofold-cli` (binary `target/release/twofold`).

Releases: pushing a `v*` tag runs `.github/workflows/release.yml`, which builds all of the above and attaches them to a draft GitHub Release for the owner to publish. The workflow can also be started by hand (Actions, Release, Run workflow) to check that the builds work, without a release.

## Contributing

Reporting a file that did not reimport is as valuable as code. Never share confidential files: test files must be synthetic or explicitly public. See `CONTRIBUTING.md`.

## License

Apache-2.0.

Not affiliated with RWS (Trados) or memoQ. Those names are trademarks of their owners.
