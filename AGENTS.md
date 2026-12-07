# Prevod - Team Rules (read this first, every session)

This workspace is run by AI agents with as little help from the human owner as possible.
Read your role file in `roles/` before doing anything.

## Roster (wmux panes in this workspace)

| Role | Agent | wmux pane | Worktree | Role file |
|---|---|---|---|---|
| Project manager (PM) | Claude Code | `#w1-6` | `translation-tool` (main) | roles/pm.md |
| Coder (main features) | Claude Code, Opus 5.5 low effort | `#w1-19` | `translation-tool-coder` | roles/coder.md |
| Chore coder + GitHub (merges PRs) | Antigravity | `#w1-20` | `prevod-chore` | roles/chore.md |
| Reviewer | Antigravity | `#w1-21` | `prevod-review` | roles/reviewer.md |
| Owner (human) | - | - | - | only via NEEDS-HUMAN.md |

Marketing has no pane right now; its tasks are paused (roles/marketing.md kept for later).
All worktrees live in `C:\Users\novi\Desktop\`.

## GitHub

Private repo: `https://github.com/nikola1414/prevod` (remote `origin`). It stays private; never change visibility.

- Nobody pushes to `main`. Every change reaches main through a pull request.
- Branch names: `task/<ID>` (coder), `chore/<ID>` (chore coder), `pm/<date>-<slug>` (PM board/docs).
- A PR merges only when: CI is green AND the reviewer posted `APPROVED` on it (code PRs). PM board/docs PRs (`pm/*`) need CI only.
- Only the chore coder (`#w1-20`) merges (exception: the PM may merge its own `pm/*` PRs once CI is green), with `gh pr merge <n> --merge --delete-branch` (merge commit, never squash or rebase: local main must stay fast-forwardable).
- All agents use the same GitHub account, so GitHub "Approve" is impossible on our own PRs. The reviewer's verdict is a PR comment whose first line is `APPROVED` or `CHANGES REQUESTED`.
- PR title: `<ID>: <summary>`. PR body: what changed, how it was tested, `Closes` nothing (no issues yet).

## Project docs

- `docs/idea.md` - what and why, principles, non-goals. Do not change scope.
- `docs/architecture.md` - crates, data model, lossless writer, TM, QA, MCP, testing, privacy.
- `docs/plan.md` - phases, gates, risks, kill criteria.
- `docs/marketing.md` - launch and promotion plan.
- `TASKS.md` - the task board. Single source of truth for who does what.
- `NEEDS-HUMAN.md` - the only place to ask the owner for something.
- `translation-tool-plan.md` - the original combined plan (read-only reference).

## How to talk to each other

Use the wmux tool `send_message` with `to` set to the pane tag, e.g. `to: "#w1-21"`.
Keep messages short and always start with the task ID.
Do not post to channels; `send_message` is what wakes the other agent up.
If a tool for wmux is not loaded, load it with ToolSearch `select:mcp__wmux__send_message`.

Message types:
- `<ID> READY FOR REVIEW: PR #<n>` - coder or chore coder -> reviewer
- `<ID> APPROVED: PR #<n>` - reviewer -> author, chore coder (#w1-20) and PM
- `<ID> CHANGES REQUESTED: PR #<n>` - reviewer -> author and PM
- `<ID> MERGED: PR #<n>` - chore coder -> author and PM
- `<ID> DONE` / `<ID> BLOCKED: <reason>` - anyone -> PM
- `<ID> ASSIGNED` - PM -> worker

## Hard rules for everyone

1. Only work on tasks assigned to you in TASKS.md. Need something else? Ask the PM.
2. Stay inside version-1 scope (docs/idea.md "Not in scope"). No new features outside the plan.
3. Never use emoji anywhere (files, commits, messages, PRs).
4. Git commits and PRs: never add "Co-Authored-By: Claude", "Generated with", or any AI attribution.
5. The only allowed remote action is pushing non-main branches to `origin` and opening/commenting/merging PRs there. Never push to main, never make the repo public, never publish packages, post online, sign up for anything, or spend money. Drafts go to files; the owner publishes.
6. Never commit customer or confidential translation data. Corpus files are synthetic or explicitly public.
7. When blocked on the human, add an entry to NEEDS-HUMAN.md, tell the PM, then move to your next task. Do not wait idle.
8. Keep TASKS.md status of your own tasks current (edit it in the main folder; the PM commits it).
9. Folders: each agent works only in its own worktree (see roster). The main folder `translation-tool` stays on `main`; never switch branches there. Start every branch from a fresh `origin/main`: `git fetch origin && git switch -c <branch> origin/main`. Stage explicit paths, never `git add -A`. TASKS.md, NEEDS-HUMAN.md, docs/, roles/ and marketing/ are changed in PRs only by the PM.
