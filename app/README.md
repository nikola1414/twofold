# Prevod desktop (pre-alpha)

A Tauri 2 shell around `crates/prevod-app`. It opens an XLIFF-family file or an SDLPPX/SDLRPX
package and shows the segments read-only (source, target, state, match %).

It lives outside the main Cargo workspace, so `cargo test --all` never needs a web view.
The load command it calls is tested in `crates/prevod-app`.

Run it (Windows 10/11 already have WebView2; Linux needs WebKitGTK 4.1 dev packages):

    cd app
    cargo run -- path/to/file.sdlxliff

Or start it with no argument and type a path, or drop a file on the window.

Side panels (memory matches, glossary hits, QA issues) read `prevod.json` in the opened
file's folder; paths are relative to that folder:

    {"tm": "memory.sqlite", "glossary": "terms.tbx"}

Ctrl+1..5 inserts a memory match, F8 jumps to the next segment with a QA issue.
