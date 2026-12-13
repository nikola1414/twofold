# Launch checklist (owner does every step; in order)

Rules for every post: say "I built this", one channel per day or two, answer every comment the same day, fix reported bugs between posts. Read each subreddit's sidebar rules before posting (2 min each). Media: `docs/demo.gif` (README, Reddit), `brag-output/brag.mp4` (Reddit video posts), `brag-output/brag.jpg` (thumbnail).

## Day 0: make it downloadable

1. Push the tag: `git tag v0.1.0` then `git push origin v0.1.0`. Wait for the Release workflow (about 20 min).
2. GitHub, Releases: open the draft, check the Windows/macOS/Linux files are attached, paste the release text below, Publish.
3. GitHub, Settings: change visibility to Public.
4. Repo home, gear next to About: description `Free, local CAT tool: open SDLXLIFF/memoQ/XLIFF, AI drafts, QA, lossless save.`, topics `rust translation xliff cat-tool mcp localization tauri`.
5. Settings, Features: enable Discussions.
6. Install the release on your own machine once and open a file. If it fails, fix before posting anything.

Release text:
> First public release. Opens XLIFF 1.2/2.x, Trados SDLXLIFF/SDLPPX and memoQ MQXLIFF, with translation memory, glossary, QA and optional AI drafts (local Ollama, OpenAI-compatible or DeepL). Saves only the targets you changed. Builds are unsigned (see README, Install). Not yet verified by importing back into real Trados/memoQ: if you try, please open a "my file didn't reimport" issue either way.

## Day 1: r/rust (engineering story, text post)

Finish `marketing/posts/rust-lossless-draft.md` first: replace "working name", "not usable yet" and the no-numbers note; add the repo link. Numbers you may use (bench/results.md): 5M-entry memory, lookup p50 23.8 ms / p95 32.3 ms; 1M import 16.8 s.
- Title: `Lossless XLIFF round-tripping in Rust: patching byte spans instead of re-serializing XML`
- Body: the draft. Last line: `Code (Apache-2.0): https://github.com/nikola1414/twofold`
- Same day: one short comment in the Rust Users Forum thread "What's everyone working on this week" with the repo link.

## Day 2: This Week in Rust

PR on github.com/rust-lang/this-week-in-rust adding your r/rust post (or the blog version) under "Project/Tooling Updates". One line: `Twofold: lossless XLIFF round-tripping and fuzzy translation memory in Rust`.

## Day 3: Show HN (Tue-Thu, 14-17h Belgrade)

- Title: `Show HN: Twofold - open-source CAT tool that saves only the bytes you changed`
- URL: the repo.
- First comment (post it yourself right away):
> I built this. Agencies send SDLXLIFF/memoQ files; free tools often re-serialize the XML and the file no longer imports cleanly. Twofold patches only the target spans you edited, everything else stays byte-identical (tested on synthetic files and 19 public files from Trados/memoQ). It has a translation memory (5M entries, ~32 ms p95 lookup), glossary, QA, and optional AI drafts that can never be confirmed by the AI. Rust + Tauri, runs locally. Honest limits: unsigned builds, reimport into real Trados/memoQ not verified yet. Feedback welcome.
- Stay in the comments for 3-4 hours.

## Day 5: r/LocalLLaMA (only if your account has some karma there)

- Title: `I built a free CAT tool where a local model drafts the translation and QA checks it (Ollama / llama.cpp)`
- Attach `brag.mp4`. Body:
> Open-source, runs offline: Ollama or any OpenAI-compatible server (I tested llama.cpp's llama-server). The model only writes drafts; tags are mapped back to the original XML and a reply that breaks them is skipped, so the file stays valid. Honest result with qwen2.5-coder 3B: 16.3% of drafts had zero tag/number QA errors, mostly numbers left in English format, which QA flags (bench/agent-gate.md). Bigger models should do better; numbers welcome. Repo: https://github.com/nikola1414/twofold

## Day 6: r/mcp (then r/ClaudeAI two days later)

- Title: `Twofold: an MCP server for translators' XLIFF/SDLXLIFF files (drafts only, human confirms)`
- Body:
> I built this. `twofold mcp` lets an agent open a file or Trados package, read segments, look up memory and glossary, write drafts and run QA. It cannot confirm a segment; only the human can, in the editor. Saves only changed spans. SKILL.md and llms.txt are in the repo. https://github.com/nikola1414/twofold
- Do not claim it is the first XLIFF MCP (others exist).

## Day 8: r/TranslationStudies (message the mods first, post after they say OK)

- Title: `I built a free, open-source CAT tool for SDLXLIFF/memoQ files. Honest feedback welcome`
- Attach `docs/demo.gif`. Body:
> I built this. It opens the files agencies send (SDLXLIFF, SDLPPX, memoQ MQXLIFF, XLIFF), with translation memory, glossary and QA, and saves only what you changed so the file should import back cleanly. AI drafts are optional and local-first; the AI can never confirm a segment. Not proven yet: importing back into real Trados/memoQ. If you have a license and 10 minutes, I'd love to hear whether a file round-trips. Free, Windows/macOS/Linux: https://github.com/nikola1414/twofold

## Day 9: r/opensource, then r/coolgithubprojects (two days apart)

- Title: `Twofold: free, open-source translation workbench that saves only the bytes you changed (Rust)`
- Attach `docs/demo.gif`, link the repo, one sentence: `I built this; it's a local CAT tool for SDLXLIFF/memoQ/XLIFF files with memory, QA and optional AI drafts.`

## Day 10: listings (forms or PRs, no posts)

1. MCP registries: Official MCP Registry, Glama, mcpservers.org, PulseMCP. Description: `MCP server for XLIFF/SDLXLIFF/MQXLIFF translation files: segments, memory, glossary, QA, drafts only.`
2. Awesome lists via PR: awesome-rust (Applications), awesome-mcp-servers, an awesome-localization list. One line each, follow their format.

## Ongoing (weekly, 15 min)

- ProZ CAT Tools Technical Help (proz.com/forum/1): answer XLIFF/reimport questions plainly; mention Twofold only if directly relevant and say you built it.
- Answer every GitHub issue within 48 h; credit reporters in release notes.
- Grants: decide on NLnet before its early-January 2027 call (marketing/grants.md).

Skipped by decision (docs/marketing.md): LinkedIn, Facebook groups, Product Hunt, waitlist, newsletters.
