# Coming from OmegaT

OmegaT is a mature, free and open-source CAT tool, and many Twofold users will keep using it. Twofold is an AI-first sibling, not a rival: both are free, both read standard formats, and your data moves freely between them.

## What carries over
- **Memory.** OmegaT keeps memories as TMX; import them directly (`twofold tm import project_save.tmx`).
- **Glossaries.** Import tab-separated or CSV glossaries, or TBX.
- **Open formats.** Projects are readable on disk: TOML plus the original files.

## Where Twofold differs
- **Agency files first.** Version 1 focuses on bilingual files from agencies: XLIFF, Trados SDLXLIFF and packages, memoQ MQXLIFF, with the goal that returned files import cleanly.
- **Lossless saving.** Only changed translations are patched into the original file.
- **AI built in, under your control.** An agent can draft from your memory over MCP or the CLI, local models included. Drafts only; you confirm.
- **Speed.** [BENCHMARK - not measured yet; will be published with the script in bench/, compared with OmegaT on the same public data.]

## Where OmegaT is ahead
- OmegaT has its own document filters (DOCX, ODT, HTML and many more). Twofold version 1 has none.
- OmegaT has years of plugins, team projects and a large community.

If you need document filters or team projects today, OmegaT is the better choice.
