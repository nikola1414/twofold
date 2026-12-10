# Needs the owner

Agents add items under "Open" as `- [ ]` lines, never under "Done". Owner: tick `[x]` and write the answer under the item.

## Open

- [ ] Phase 0: run the 15 translator interviews. Kit READY: marketing/phase0-outreach.md (script, notes template, posts for ProZ, r/TranslationStudies, LinkedIn, Facebook groups, sample-file and reimport-tester requests). Fill in [email]/[link], then post from your own accounts.
- [ ] Phase 0: collect real non-confidential test packages; drop them in `corpus/real/` (git-ignored by default; tell the PM which may be committed).
- [ ] Phase 0: recruit 3-5 reimport testers with Trados/memoQ licenses. Most urgent test once T-007/T-008 merge: a real SDLPPX from Trados, edited with `prevod`, returned as SDLRPX and opened back in Trados (our package and SDLXLIFF code is built only on synthetic files so far). Also ask testers to check segment statuses after reimport: a segment confirmed in Prevod should show as translator-confirmed ("Translated" in Trados, "Confirmed" / ManuallyConfirmed in memoQ), never as reviewed or approved. memoQ status names come from public docs and need checking against a real .mqxliff.
- [ ] Name (M-001, see marketing/name-check.md): "Prevod" is usable as working/crate name but weak as a brand (generic word in Serbian/Croatian/Bosnian, prevod.com taken, GitHub user taken). Before the landing page goes live:
  - [ ] Search "PREVOD", "Prevodnik", "TMforge" on TMview (https://www.tmdn.org/tmview), classes 9 and 42.
  - [ ] Check at a registrar whether prevod.app / prevod.dev are free.
  - [ ] Decide the public name: keep Prevod, or Prevodnik / TMforge / Xlate Bench.
- [ ] Before posting anywhere: read the live rules of the channels marked "verify live" in marketing/channels.md (about 10 min), and ask ProZ moderators where a feedback request may go.
- [ ] Grants (M-007, marketing/grants.md): check nlnet.nl for the next call deadline (expected early Jan 2027) and decide whether to apply; fill [OWNER BACKGROUND] and [AMOUNT].
- [ ] Draft for later, not to post yet: marketing/posts/rust-lossless-draft.md (M-011 r/rust post). Needs the repo URL; post only after you decide timing.
- [ ] Phase 2 started before the Phase 1 gate (decision log in TASKS.md). Veto here if you want the team to wait.
- [ ] Phase 2 gate, later: install OmegaT for the benchmark comparison, and find 3 translators for a blind review of fuzzy match scores.
- [ ] Phase 3 gate (T-030): run the agent gate with a real local model, since no Ollama is on the build machine. Install Ollama, `ollama pull qwen2.5`, then in the repo: `cargo run --release -p prevod-bench --bin agent-gate -- --provider ollama:qwen2.5 --report bench/agent-gate.md`. The figure to read is "zero tag or number QA errors".
- [ ] v0.1 release (after C-004/C-005 merge): the Release workflow builds UNSIGNED installers into a draft GitHub Release. Decide: ship v0.1 unsigned (users see SmartScreen/Gatekeeper warnings), or buy a Windows code-signing certificate and an Apple Developer account (99 USD/yr) and add the secrets. Flatpak is not built; say if you want it. To release: `git tag v0.1.0 && git push origin v0.1.0` (agents never tag main releases without you), then publish the draft release.
- [ ] Phase 4 gate: find 5 beta translators to finish a real paid job end to end in Prevod (installer from the draft release).

## Done

- [x] GitHub repo: owner asked the PM (2026-12-07) to create a private repo and work via PRs. Created as nikola1414/prevod (private). If you want branch protection enforced by GitHub (not just by team rules) on a private repo, that needs GitHub Pro or a public repo.
