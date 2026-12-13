# Contributing to Twofold (outline)

1. **Welcome.** Translators and developers are both welcome. Reporting a file that did not reimport is as valuable as code.
2. **Ground rules.** Scope is version 1 (docs/idea.md): bilingual files only, no document filters, no team server. Please open an issue before large changes.
3. **Never share confidential files.** Test files must be synthetic or explicitly public. PRs with client material will be closed and the history cleaned.
4. **Getting started.** Install Rust stable; `cargo test --all`; layout of crates (twofold-core, twofold-xliff, twofold-cli, ...). [LINK TO architecture.md]
5. **The one promise.** Any change to a file writer needs a byte-identical no-op round-trip test on the corpus. Explain how the golden corpus works.
6. **QA checks.** Each check is a pure function `check(segment, ctx) -> Vec<Issue>`; add a unit test per check. Good first issues live here.
7. **Agents draft, humans confirm.** Do not add code paths that let agent-origin writes set Confirmed.
8. **Style.** `cargo fmt`, `cargo clippy -D warnings`, small PRs, one topic each.
9. **AI-assisted contributions.** Allowed; say so in the PR and make sure you understand and tested the code.
10. **Code of conduct and license.** [CODE OF CONDUCT - choose]; contributions under Apache-2.0.
