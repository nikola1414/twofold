# Twofold - Promotion

<!-- Owner decision 2026-12-08: Twofold is a free, open-source GitHub project, not a marketed product. -->

## Stance (owner decision, do not change)

- Twofold is a **free, open-source project on GitHub**. It is not launched or marketed as an app.
- **No** waitlist, landing page, Product Hunt, LinkedIn/Facebook campaigns, newsletters, paid ads, or "launch" hype.
- The goals are **GitHub stars, contributors, and credibility on GitHub, Reddit and Hacker News**.
- The repo is the product page. Downloads are GitHub Releases.

## 1. The repo is everything

- [ ] A README whose first screen shows a **GIF of the agent pre-translating, then QA turning green, then export**, plus a one-line install
- [ ] An honest **Limitations** section near the top; test counts, corpus size and reimport results
- [ ] A **benchmarks** section with a reproducible script (Twofold vs OmegaT)
- [ ] Short guides in `docs/` ("From Trados", "From memoQ", "From OmegaT", privacy FAQ). No separate docs site needed.
- [ ] GitHub Releases with binaries for the three operating systems (unsigned is acceptable for an open-source project; say so in the README)
- [ ] GitHub Discussions, issue templates (bug, format request, "my file didn't reimport"), CONTRIBUTING.md, a license
- [ ] 10+ issues labelled `good first issue` (new format checks, new QA rules)
- [ ] Topics on the repo: rust, translation, xliff, cat-tool, mcp, localization, tauri

## 2. Where to post (once v0.1 is usable)

| Channel | What to post | Notes |
|---|---|---|
| **r/rust** | Technical write-up: "Lossless XLIFF round-tripping and a 5M-segment fuzzy matcher in Rust" | The engineering story, not a product pitch. Also the weekly "What's everyone working on" thread. |
| **Show HN** | "Show HN: Twofold - an open-source, agent-native translation tool in Rust" | Weekday 8-10am US Eastern. Link the repo. Stay in the comments. One try. |
| **This Week in Rust** | PR adding the write-up | Free, high reach |
| **r/LocalLLaMA** | Fully local AI translation with Ollama and your own translation memory | Lead with local and privacy |
| **r/mcp, r/ClaudeAI** | Demo of an agent driving it over MCP | Show the workflow |
| **r/TranslationStudies** | "I built a free, open-source CAT tool; honest feedback welcome" | Read the rules first; ask for feedback, not promotion |
| **r/opensource, r/coolgithubprojects** | Short GIF post | Low effort, steady stars |
| **MCP registries, awesome lists** | awesome-rust, awesome-mcp-servers, localization lists, MCP registries | Free listings; only after v0.1 is usable |
| **ProZ / OmegaT user groups** | Optional: same honest feedback post | Position as an AI-first sibling of OmegaT, not a rival |

Avoid r/translator (translation requests only). Space the posts out over one or two weeks, fixing reported bugs between them.

## 3. Credibility rules

- Always say "I built this". Disclosed self-promotion is accepted; hidden promotion gets removed.
- Participate in r/rust and r/TranslationStudies for a few weeks before posting your own project.
- Never use bought stars, upvote rings or sock-puppet accounts.
- Answer every issue and comment; credit users who report format bugs.

## 4. After the first posts

- Release notes on GitHub Releases
- An occasional technical write-up for r/rust and This Week in Rust when something interesting ships

## 5. Metrics

- GitHub stars, forks, contributors with merged PRs
- Issues opened by real users, especially "file didn't reimport" (target: below 0.5% of exports)
