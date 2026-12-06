# M-001 Name check: "Prevod"

Checked 2026-12-06 by the marketing manager. Registry checks were direct API lookups; domains were DNS lookups only (not whois). Nothing was registered or reserved.

## Results

| Where | Result | Notes |
|---|---|---|
| crates.io `prevod` | Free (API 404) | https://crates.io/api/v1/crates/prevod |
| npm `prevod` | Free (registry 404) | https://registry.npmjs.org/prevod |
| GitHub user/org `prevod` | Taken | Inactive personal account, 0 public repos, created 2017. Use an org such as `prevod-app` or `prevod-dev`. |
| GitHub repos named "prevod" | No conflict | About 10 small student repos (Czech/Serbian "prevod" = conversion/translation), none over 10 stars, none a CAT tool. |
| prevod.com | Registered | Resolves (207.207.210.107). Not available at normal price. |
| prevod.app, prevod.dev | Unclear | DNS gave no address record; that suggests unregistered but is not proof. Owner must confirm at a registrar. |
| EUIPO / TMview | Not checked | Web search found no "PREVOD" mark, but the TMview database cannot be queried by our tools. Owner action, see NEEDS-HUMAN.md. |
| Existing products | Minor | "Dr Prevod" (SourceForge, Croatian-Serbian word-list converter, GPL): https://sourceforge.net/projects/prevodjenje . Different market. |

## Risks

1. "Prevod" is the ordinary word for "translation" in Serbian, Croatian and Bosnian. A trademark for translation software is likely to be refused as descriptive in those markets, and any local agency can use the word freely.
2. Search: "prevod" returns generic translation apps and agencies, so the product will be hard to find in the Balkan region.
3. No .com.

Verdict: usable as a working and crate name; weak as a protected brand. Not a blocker for Phase 1.

## 3 alternatives (crates.io and npm both free as of 2026-12-06)

| Name | Why | Check still needed |
|---|---|---|
| Prevodnik | Keeps the origin ("translator" in Slavic languages), more distinctive than the plain word. | domains, TMview |
| TMforge | Says what it does to translators (translation memory); fits a Rust tool. | domains, TMview, similar "Forge" marks |
| Xlate Bench | Plain English, describes a translation workbench. | domains, TMview |

Recommendation: keep "Prevod" as the working name and repo name; decide the public brand after the owner's TMview check and before the landing page (M-003) goes live.

## Sources
- crates.io API, npm registry, GitHub API (users/prevod, repo search q=prevod), queried 2026-12-06
- Dr Prevod: https://sourceforge.net/projects/prevodjenje
- EUIPO free search tools (TMview): https://intellectual-property-helpdesk.ec.europa.eu/news-events/news/euipo-launches-early-tm-screening-streamline-trademark-applications-2025-11-07_en
