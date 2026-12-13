# Twofold - working rules

One session: the owner and Claude Code. No subagents, no other panes.

- Docs: docs/idea.md (scope, non-goals), docs/architecture.md, docs/plan.md, TASKS.md (remaining work + decision log).
- Stay inside version-1 scope (docs/idea.md "Not in scope").
- Repo nikola1414/twofold stays private. Changes reach main through a PR: `git switch -c <branch> origin/main`, stage explicit paths, merge with `gh pr merge <n> --merge --delete-branch` once CI is green.
- Never publish packages, post online, sign up for anything or spend money. Drafts go to files; the owner publishes.
- Never commit customer or confidential translation data. corpus/ holds only synthetic files or openly licensed public samples, credited in corpus/real/CREDITS.md.
- No emoji anywhere. No AI attribution in commits or PRs.
