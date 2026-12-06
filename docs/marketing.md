# Prevod - Marketing

<!-- Split from translation-tool-plan.md (section 12). Owner: marketing manager. -->

## 12. Launch and promotion plan

### 12.1 Before launch (start in Phase 1, not at the end)
- **Build in public:** post weekly progress on X and Bluesky (#rustlang, #xl8, #translation), LinkedIn (translators live there) and a short dev log on dev.to or your own blog.
- **Start a waitlist** (a simple form) and link it everywhere. Aim for 300+ emails before launch.
- **Win your testers' trust first.** Your 5–15 beta translators become the people who vouch for you on launch day.
- Join the communities **4–6 weeks early** and contribute without promoting (answer questions about XLIFF, TMs, QA). Reddit and forums punish new accounts that only post their own project.

### 12.2 Assets you must have on launch day
- [ ] A README whose first screen shows a **GIF of the agent pre-translating, then QA turning green, then export**, plus a one-line install
- [ ] A **60–90 second demo video** (YouTube, and uploaded natively to X and LinkedIn)
- [ ] A docs site (mdBook) with a quick start, a "From Trados", "From memoQ" and "From OmegaT" guide each, an FAQ about privacy, and an AI explainer
- [ ] **Signed installers** for all three operating systems. Unsigned apps trigger security warnings that kill trust with non-developers.
- [ ] A **benchmarks page** with a reproducible script (Prevod vs OmegaT)
- [ ] A Discord or Matrix server, GitHub Discussions, and issue templates (bug, format request, "my file didn't reimport")
- [ ] 10+ issues labelled `good first issue` (new format checks, new QA rules)
- [ ] Listings in the MCP registries ready to submit (see the table)

### 12.3 Channels

**Developer and Rust channels** (for stars, contributors and credibility):

| Channel | What to post | Notes |
|---|---|---|
| **Hacker News** (Show HN) | "Show HN: Prevod – an open-source, agent-native translation tool in Rust" | Post a weekday at 8–10am US Eastern (14–16h Belgrade). Link the GitHub repo. Stay in the comments for 6+ hours. One try; don't repost the same week. |
| **r/rust** | Technical write-up: "Lossless XLIFF round-tripping and a 5M-segment fuzzy matcher in Rust" | r/rust likes the engineering story more than the product. Also mention it in the weekly "What's everyone working on" thread. |
| **This Week in Rust** | PR adding your blog post under the project updates section | Free and high reach in the Rust world |
| **r/opensource, r/coolgithubprojects** | Short demo GIF post | Low effort, steady stars |
| **r/LocalLLaMA** | "Fully local AI translation with Ollama + your own translation memory" | Lead with the local and privacy angle |
| **r/ClaudeAI, r/mcp** | Demo of Claude driving it through MCP | Show the workflow, not just a feature list |
| **MCP registries** | Official MCP Registry, Glama, mcpservers.org, Smithery, PulseMCP | Submit on launch day |
| **Awesome lists** | PRs to awesome-rust, awesome-mcp-servers, awesome-translation/localization lists | Only after v0.1 is usable |
| **Lobsters** | Link to the technical blog post | Invite-only; ask someone who has an account |
| **Product Hunt** | Launch a week *after* HN | Needs a supporter list ready; good for non-developer reach |

**Translator channels** (your actual users; be humble and helpful):

| Channel | What to post | Notes |
|---|---|---|
| **ProZ.com forums** (CAT tools section) | "I built a free, open-source CAT tool for Mac/Linux/Windows; looking for feedback" | Supervertaler announced its MCP here, so the audience exists. Disclose that you're the author. Answer every reply. |
| **r/TranslationStudies** | Feedback request plus the privacy/local angle | Read the rules first. Frame it as asking for feedback, not an ad. |
| **LinkedIn** | A personal post from you plus each beta tester's own post | Translators are very active there; tester posts are worth more than yours |
| **Translator Facebook groups** | Only where the rules allow tool posts | Ask the admins first |
| **TranslatorsCafe forums, OmegaT user groups** | "Mac/Linux, works with your TMX, open source" | Respect OmegaT: position Prevod as an AI-first sibling, not a rival |
| **Localization developers** (r/localization, the Locworld community) | The CLI and MCP angle: QA in CI | A second audience: developers who localize software |
| **Translation podcasts and YouTubers** | Offer a 15-minute demo | Later, once there are real users |

Avoid **r/translator**: it's for translation requests, not tool promotion.

### 12.4 Launch week sequence

| Day | Action |
|---|---|
| **Mon** | Release v0.1 and installers. Docs live. MCP registry submissions. Email the waitlist. |
| **Tue** | **Show HN** (morning US Eastern). Personal LinkedIn post. Testers post their own experience. |
| **Wed** | **r/rust** technical post plus blog post. This Week in Rust PR. ProZ forum post. |
| **Thu** | r/LocalLLaMA (local angle), r/ClaudeAI / r/mcp (agent demo). r/TranslationStudies feedback post. |
| **Fri** | r/opensource and r/coolgithubprojects. Collect feedback; ship a v0.1.1 fixing the top 3 issues. |
| **Next Tue** | **Product Hunt** launch. Post the changelog ("You asked, we shipped") everywhere. |

**Don't post everywhere on the same day.** Staggering lets you fix bugs between waves, and every wave sees a better product.

### 12.5 Post templates

**Show HN**
> Show HN: Prevod – open-source, agent-native translation tool (Rust)
>
> Hi HN, I built Prevod, a translation workbench for professional translators. It opens the bilingual files agencies send (XLIFF, Trados SDLXLIFF, memoQ), does fuzzy translation-memory matching (about 15 ms at 1M segments), runs QA, and returns files that reimport cleanly. An AI agent can drive it over MCP: it pre-translates from *your* memory and glossary, but it can only write drafts; the human confirms every segment. Everything runs locally by default (Ollama works). The hardest part was lossless round-tripping: we patch the original bytes instead of regenerating the file. Benchmarks vs OmegaT and the test corpus are in the repo. I'd love feedback, especially from translators and anyone who has fought with XLIFF.

**r/rust**
> Title: Lossless XLIFF round-tripping + a 5M-segment fuzzy matcher: lessons from building a translation tool in Rust
> Body: the problem (agency files must reimport exactly) → the byte-span patching design → trigram retrieval and word-level Levenshtein scoring → benchmark table → what was hard (input methods in Tauri, SDLXLIFF quirks) → repo link plus "good first issues".

**ProZ / r/TranslationStudies**
> Title: I built a free, open-source CAT tool that runs on Mac/Linux/Windows; would love your honest feedback
> Body: who you are, why you built it, what it does today (file types, TM, QA), **what it doesn't do yet** (no DOCX filters), the privacy stance (local, no account, AI opt-in), how to report a file that doesn't reimport, and a thank-you. No hype words.

### 12.6 Credibility rules (2026 is full of AI-generated look-alike repos)
- Show **real people** using it: tester quotes with permission.
- Publish **test counts, corpus size and reimport results** in the README.
- Keep an honest "Limitations" section near the top.
- Never use bought stars, upvote rings or sock-puppet accounts. Communities detect them and ban permanently.
- Always say "I built this". Disclosed self-promotion is accepted; hidden promotion gets removed.

### 12.7 After launch
- Weekly release notes posted to GitHub, Discord and LinkedIn
- A monthly technical blog post (r/rust and This Week in Rust each time)
- A "File of the week": fix a format edge case a user reported and credit them publicly
- Talk proposals: a Rust meetup or conference talk, and a translation-conference demo (ATA and similar events)

### 12.8 Metrics that matter (stars come second)
- **Weekly active translators** (opt-in ping or download proxies)
- **Files exported** and **reimport failures reported** (target: below 0.5%)
- Jobs completed end to end by beta users
- Contributors with merged PRs
- GitHub stars and registry installs (vanity, but useful for grants)

