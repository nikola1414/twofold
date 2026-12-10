# Prevod

A free, open-source translation workbench for freelance translators. Rust core, runs on Mac, Linux, and Windows.

Prevod opens the bilingual files agencies send (XLIFF 1.2, XLIFF 2.0/2.1, Trados SDLXLIFF/SDLPPX, memoQ MQXLIFF), checks tags and numbers, and patches only your changed translations back into the original file.

> Status: pre-alpha, private repository. Early development, not usable for real jobs yet. The file core works and is tested on synthetic files, but returned files have not yet been verified by importing them into real Trados or memoQ. Nothing is released.

## Limitations (read this first)

- **Early development, not usable for real jobs yet.** Working today: reading and writing XLIFF 1.2, XLIFF 2.0/2.1, Trados SDLXLIFF, memoQ MQXLIFF (single files), and building a Trados return package (SDLRPX) from an SDLPPX package; the `prevod inspect` and `prevod qa` (tags and numbers) CLI commands; TMX import/export and trigram indexing in `prevod-tm`. No editor UI, TM fuzzy scoring CLI, or MCP/AI features yet.
- **Bilingual files only.** No Word, InDesign, or PowerPoint filters of its own. It works with files an agency has already prepared.
- **No team features.** No shared server, project management, or invoicing.
- **Reimport is not verified yet.** Byte-level tests pass on synthetic files, but no file has yet been imported into real Trados or memoQ by a tester. Until that happens, do not use Prevod on client work.

## Supported formats

| Format | Status |
|---|---|
| XLIFF 1.2 | Reads and writes; reimport not verified |
| Trados SDLXLIFF; SDLPPX -> SDLRPX | Reads and writes; reimport not verified |
| XLIFF 2.0 / 2.1 | Reads and writes; reimport not verified |
| memoQ MQXLIFF (single files) | Reads and writes; reimport not verified |

## Crates

- `prevod-core` — data model (Project, File, Unit, Segment, RichText/Run, State, Provenance) and command/transaction layer
- `prevod-xliff` — streaming reader and lossless patch writer for XLIFF 1.2, XLIFF 2.x, SDLXLIFF, and MQXLIFF
- `prevod-pkg` — SDLPPX unzip and SDLRPX rebuild with timestamped backups
- `prevod-qa` — QA checks (tag mismatch/order, number mismatch)
- `prevod-tm` — SQLite-backed translation memory storage, TMX 1.4b import/export (UTF-8 and UTF-16), and trigram indexing
- `prevod-cli` — CLI (`prevod inspect`, `prevod qa`)

## Build and test

Requires Rust (edition 2024).

```sh
cargo test --all
```

To run formatting and lint checks:

```sh
cargo fmt --all -- --check
cargo clippy --all-targets -- -D warnings
```

## Build installers locally

The desktop app (`app/`, Tauri 2) is outside the Cargo workspace. Node (for `npx`) and Rust are required. Linux also needs `libwebkit2gtk-4.1-dev libayatana-appindicator3-dev librsvg2-dev patchelf`; Windows needs WebView2 (already on Windows 10/11).

```sh
cd app
npx @tauri-apps/cli@2 build --bundles nsis      # Windows: nsis, msi
npx @tauri-apps/cli@2 build --bundles dmg       # macOS
npx @tauri-apps/cli@2 build --bundles appimage  # Linux
```

Installers land in `app/target/release/bundle/`. They are unsigned: Windows SmartScreen and macOS Gatekeeper warn on first run. The CLI alone: `cargo build --release -p prevod-cli` (binary `target/release/prevod`).

Releases: pushing a `v*` tag runs `.github/workflows/release.yml`, which builds all of the above and attaches them to a draft GitHub Release for the owner to publish. The workflow can also be started by hand (Actions, Release, Run workflow) to get the files as run artifacts without a release.

## License

Apache-2.0.

Not affiliated with RWS (Trados) or memoQ. Those names are trademarks of their owners.
