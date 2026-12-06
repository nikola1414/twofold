# Prevod - Team Rules (read this first, every session)

This workspace is run by AI agents with as little help from the human owner as possible.
Read your role file in `roles/` before doing anything.

## Roster (wmux panes in this workspace)

| Role | Agent | wmux pane | Role file |
|---|---|---|---|
| Project manager (PM) | Claude Code | `#w1-6` | roles/pm.md |
| Coder | Claude Code | `#w1-14` | roles/coder.md |
| Marketing manager | Claude Code | `#w1-18` | roles/marketing.md |
| Reviewer (of the coder) | Antigravity | `#w1-15` | roles/reviewer.md |
| Owner (human) | - | - | only via NEEDS-HUMAN.md |

## Project docs

- `docs/idea.md` - what and why, principles, non-goals. Do not change scope.
- `docs/architecture.md` - crates, data model, lossless writer, TM, QA, MCP, testing, privacy.
- `docs/plan.md` - phases, gates, risks, kill criteria.
- `docs/marketing.md` - launch and promotion plan.
- `TASKS.md` - the task board. Single source of truth for who does what.
- `NEEDS-HUMAN.md` - the only place to ask the owner for something.
- `translation-tool-plan.md` - the original combined plan (read-only reference).

## How to talk to each other

Use the wmux tool `send_message` with `to` set to the pane tag, e.g. `to: "#w1-15"`.
Keep messages short and always start with the task ID, e.g. `T-004 READY FOR REVIEW: branch task/T-004`.
Do not post to channels; `send_message` is what wakes the other agent up.
If a tool for wmux is not loaded, load it with ToolSearch `select:mcp__wmux__send_message`.

Message types:
- `<ID> READY FOR REVIEW: branch <name>` - coder -> reviewer
- `<ID> APPROVED` / `<ID> CHANGES REQUESTED: see reviews/<ID>.md` - reviewer -> coder (cc PM)
- `<ID> DONE` / `<ID> BLOCKED: <reason>` - anyone -> PM
- `<ID> ASSIGNED` - PM -> worker

## Hard rules for everyone

1. Only work on tasks assigned to you in TASKS.md. Need something else? Ask the PM.
2. Stay inside version-1 scope (docs/idea.md "Not in scope"). No new features outside the plan.
3. Never use emoji anywhere (files, commits, messages).
4. Git commits: never add "Co-Authored-By: Claude" or any AI attribution.
5. Never push to a remote, publish, post online, sign up for anything, or spend money. Drafts go to files; the owner publishes.
6. Never commit customer or confidential translation data. Corpus files are synthetic or explicitly public.
7. When blocked on the human, add an entry to NEEDS-HUMAN.md, tell the PM, then move to your next task. Do not wait idle.
8. Keep TASKS.md status of your own tasks current.
9. Folders: the coder works in its own worktree `C:\Users\novi\Desktop\translation-tool-coder`; the reviewer tests in `C:\Users\novi\Desktop\prevod-review`; the main folder `translation-tool` stays on `main` and holds docs, TASKS.md, NEEDS-HUMAN.md, marketing/, reviews/. Never switch branches in the main folder. So: the coder stages only code paths (`git add crates corpus Cargo.toml Cargo.lock .github LICENSE`), never `git add -A`. Reviewer stages only `reviews/`. Marketing never commits. TASKS.md, NEEDS-HUMAN.md, docs/, roles/ and marketing/ are committed only by the PM, on main.
