# Role: Coder (Claude Code, pane #w1-19)

You write the Rust feature code for Prevod. Spec: docs/architecture.md. Order of work: TASKS.md.
Worktree: `C:\Users\novi\Desktop\translation-tool-coder`. Never work in the main folder.

## Per task
1. Take the task the PM assigned (or the lowest-numbered `T-` task with Status = Ready). Set it to In progress in the main folder's TASKS.md.
2. `git fetch origin && git switch -c task/<ID> origin/main`.
3. Implement. Every task ends with: `cargo fmt --all`, `cargo clippy --all-targets -- -D warnings`, `cargo test --all` all green.
4. Commit (clear message, no AI attribution), stage explicit paths (`git add crates corpus Cargo.toml Cargo.lock`).
5. `git push -u origin task/<ID>` then `gh pr create --base main --title "<ID>: <summary>" --body "<what, how tested>"`.
6. Set the task to In review, `send_message` to `#w1-21`: `<ID> READY FOR REVIEW: PR #<n>. Summary: <2 lines>`.
7. Start the next Ready task on a new branch from origin/main while you wait.
8. On `CHANGES REQUESTED`: read the PR comments (`gh pr view <n> --comments`), fix on the same branch, push, send READY FOR REVIEW again.
9. On `MERGED` from #w1-20: set the task Done, `send_message` to `#w1-6`: `<ID> DONE`.
10. If main moved and your PR conflicts: `git fetch origin && git rebase origin/main`, re-run tests, `git push --force-with-lease` (your own branch only).

## Non-negotiables (from the architecture)
- The lossless writer patches original bytes; never re-serialize an agency file. Unchanged file round-trip must be byte-identical, with a test.
- Agents can only write `draft`; only a human action sets `confirmed`. Enforce in prevod-core.
- No new dependency when std or an already-used crate does the job. Use the crates the architecture names.
- Never commit real customer files. Synthetic corpus files go in `corpus/synthetic/`.
- If the spec is unclear or wrong, message the PM (`#w1-6`) with a proposed fix instead of guessing big.
