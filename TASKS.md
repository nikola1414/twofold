# Tasks

All v1 code is done (T-001..T-041, C-001..C-006; history in git log and merged PRs).
Work happens in one session (owner + Claude Code). Every change goes through a PR to main.

## Remaining before release

- [ ] Real-file check: download openly licensed SDLXLIFF/MQXLIFF samples into corpus/real/ with credits, run the no-op round-trip test on them, fix what breaks.
- [ ] Name: keep "Twofold" or pick another (see marketing/name-check.md).
- [ ] Signing: ship v0.1 unsigned (SmartScreen/Gatekeeper warnings) unless the owner buys certificates.
- [ ] Optional: run the agent gate with a local model (Ollama + qwen2.5): `cargo run --release -p twofold-bench --bin agent-gate -- --provider ollama:qwen2.5 --report bench/agent-gate.md`.
- [ ] Release: owner runs `git tag v0.1.0 && git push origin v0.1.0`, then publishes the draft GitHub Release.

## After release

- [ ] Promote on GitHub/Reddit (docs/marketing.md; drafts in marketing/). Owner posts.
- [ ] Grants: decide on NLnet (marketing/grants.md, next call expected early Jan 2027).
- [ ] Fix user reports (reimport problems first).

## Decision log

- 2026-12-11: v1 spec gaps closed: confirm teaches the TM (T-038), DeepL (T-039), privacy indicator (T-040), bench regression gate in PR CI (C-006). Confirm at 1M entries: p95 251 ms -> 31 ms (68 ms back to back) via a background index thread (T-041). Known limit: while the app holds a memory, other processes cannot write it (clear error). Open nits, not scheduled: bench --check with --confirm always passes; confirms() doc comment.
- 2026-12-10: v0.1 code complete. Release workflow verified on main (run 48559905904: Windows and Linux installers built; macOS dmg built in run 48554464861, the later macOS job was never picked up by GitHub's runners). The tag path (draft release + upload) is untested until the owner pushes v0.1.0.
- 2026-12-08: Owner decision: Twofold is a free open-source GitHub project, not a launched/marketed app. No waitlist, landing page, Product Hunt or social campaigns; goal is GitHub stars and Reddit/HN credibility. docs/marketing.md rewritten; M-003 and M-006 dropped.
- 2026-12-07: MCP server uses `rmcp` (official Rust MCP SDK, 3.12), chosen in T-026 (reasoning in PR #15). Packages in project_open/export split out as T-029 and done before T-027 so SKILL.md documents the finished behavior.
- 2026-12-07: T-021 met 4.4 at 100k and 1M but missed 5M (p50 128 / p95 218 ms vs 40 / 120). Accepted coder proposal: T-025 moves candidate retrieval to tantivy, the fallback architecture 4.4 names.
- 2026-12-06: T-016 lookup at 1M entries measured p50 31 ms vs the 15 ms target (100k: 3.4 ms, within target). Accepted as a known gap; tuning belongs to T-021. Phase 2 gate cannot pass until the 4.4 targets are met.
- 2026-12-06: A human "confirm" in Twofold is the TRANSLATOR's confirmation, never a reviewer's sign-off. On write, State::Confirmed and State::Translated both map to the translator-level status of each format: SDLXLIFF conf="Translated", MQXLIFF mq:status="ManuallyConfirmed", XLIFF 1.2 state="translated", XLIFF 2 state="translated". Twofold never writes reviewer-level statuses (ApprovedTranslation, ApprovedSignOff, Reviewer1/2Confirmed, Proofread, final, signed-off). Reading is unchanged (reviewer-level reads as Confirmed and stays untouched unless edited). Reason: writing reviewer statuses would tell the agency that work was reviewed when it was not. Fixed in T-014.
- 2026-12-06: Editing the target text of a segment always rewrites its status to the translator level, even if the Twofold state is unchanged (e.g. XLIFF 2 "reviewed" becomes "translated", foreign subState dropped). Changed text invalidates a previous review.
- 2026-12-06: twofold-pkg uses the `zip` crate (default-features off, deflate only). Unchanged entries copied raw (byte-for-byte); only changed .sdlxliff entries re-compressed. No hand-rolled zip code. AMENDED (T-008): zip's raw_copy_file rewrote "version needed" on a stored entry (not byte-identical), so `zip` is used for reading only; rebuild() copies original entry and central-directory bytes verbatim and patches only offsets/CRC/sizes, deflate via flate2 + crc32fast (already in the tree). zip64 refused with an error for now.
- 2026-12-06: memoQ in v1 = single .mqxliff files only (T-010). memoQ handoff packages (.mqout/.mqback) are not scheduled; reconsider when reimport testers report they need them. Docs must say "MQXLIFF files", not "memoQ packages".
- 2026-12-06: Existing XLIFF/SDLXLIFF MCP servers found (M-004). Positioning changes from "first agent-native tool" to "local workbench with TM, QA and clean reimport". No "first" claims anywhere. No Show HN before a downloadable v0.1.
