# M-009 Demo video script (60-90 s) and README GIF storyboard

Status column: BUILT = exists on main; PLANNED = in the plan, not built (phase in brackets). As of 2026-12-06 nothing is merged to main, so every shot is PLANNED. Do not record until every shot used is BUILT. Never show client material: use a synthetic or public-text package.

Demo job: a Trados package (.sdlppx) of about [WORD COUNT - choose] words made from public text (e.g. an EU document), EN -> DE, with tags and numbers. TM: a TMX built from the public EU DGT-TM. Agent: Claude over MCP, or a local Ollama model for the privacy cut.

## Video (target 75 s)

| # | Time | Shot | Voice-over / caption | Needs | Status |
|---|---|---|---|---|---|
| 1 | 0-5 s | Finder/Explorer: double-click the .sdlppx from an agency email | "An agency sends a Trados package. I'm on a Mac." | Editor app opens packages [Phase 4], SDLPPX [T-008] | PLANNED |
| 2 | 5-12 s | Editor shows segments, states, word counts | "It opens as is. No conversion, no Windows." | Editor app [Phase 4] | PLANNED |
| 3 | 12-18 s | Terminal: `twofold tm import my-memory.tmx` finishes | "My own translation memory, imported locally." | TMX import [Phase 2] | PLANNED |
| 4 | 18-35 s | Claude chat: "Pre-translate this job from my memory and glossary." Side by side, segments fill in, marked Draft, with match % | "The agent drafts from my memory. It can only write drafts." | MCP server, segments_write as draft, tm_lookup [Phase 3] | PLANNED |
| 5 | 35-45 s | QA panel: 2 issues (a missing tag, a number 1,000.5 vs 1.000,5), agent fixes, panel turns green | "QA catches tags and numbers before the agency does." | qa_run, tag + number checks [T-006, Phase 3] | PLANNED |
| 6 | 45-58 s | Human reviews: edits one segment, confirms segments with a keystroke; provenance tooltip shows "agent, model X, time" | "I check and confirm every segment. Each one shows who wrote it." | Editor confirm + provenance [Phase 3-4] | PLANNED |
| 7 | 58-68 s | `export` -> .sdlrpx; then Trados (a tester's machine) imports it with no errors | "The return package imports cleanly into Trados." | SDLRPX build [T-008], real reimport test | PLANNED |
| 8 | 68-75 s | Title card: name, "free and open source", repo URL, "runs locally" | "Free, open source, local by default." | Final name, repo | PLANNED |

Optional privacy cut (replace shot 4): same flow with `--provider ollama:[MODEL]` and Wi-Fi visibly off. Only if it really works offline.

Rules: no speed-ups without an on-screen "2x" label; no timing claims in captions unless measured ([BENCHMARK - not measured yet]); keep the real Trados import in one continuous take.

## README GIF storyboard (about 15 s, no audio, under [SIZE - e.g. 5 MB])

Terminal only, so it can be made before the editor app exists.

| # | Frame | Needs | Status |
|---|---|---|---|
| 1 | `twofold inspect job.sdlppx` shows segments by state: 0 translated | inspect [T-005], SDLPPX [T-008] | PLANNED |
| 2 | Agent (Claude Code or MCP client) runs pre-translate; counter of Draft segments rises | MCP / `twofold pretranslate` [Phase 3] | PLANNED |
| 3 | `twofold qa job.sdlppx`: 2 issues in red -> fixed -> "0 blocking issues" in green | qa [T-006] | PLANNED |
| 4 | `twofold export job.sdlppx --out job.sdlrpx` -> "written, backup at ..." | export [T-008] | PLANNED |

Earliest version possible after Phase 1: frames 1, 3, 4 with a hand-edited file instead of the agent (honest caption: "agent step coming").

Recording tools (suggestion): asciinema + agg for the GIF; OBS for the video.
