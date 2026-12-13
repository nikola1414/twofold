# Coming from Trados

Twofold is not a Trados replacement for everything. It is for translators who receive Trados files from agencies and want to work on them, on any operating system, and send them back.

## What works the same way
- **Packages.** Open the `.sdlppx` package the agency sends. When you are done, Twofold builds the return package (`.sdlrpx`) to send back. [STATUS - planned, T-008]
- **SDLXLIFF files.** Open single `.sdlxliff` files directly.
- **Segment status.** Trados confirmation levels are read and written back, so the agency sees the statuses they expect.
- **Your memory.** Export your Trados translation memory as TMX and import it into Twofold (`twofold tm import my.tmx`). Fuzzy matches show a percentage and a diff.
- **Glossaries.** Import termbases as TBX or CSV.

## What is different
- Twofold patches only the translations you change into the original file. Everything else stays byte-for-byte as the agency sent it.
- QA runs on tags, numbers, terminology, punctuation, whitespace, length limits and consistency. Export is blocked while a tag error exists, unless you force it.
- AI can draft from your own memory and glossary, but drafts only; you confirm.

## What Twofold does not do (version 1)
- No Word, PowerPoint or InDesign files of its own: work from the package the agency prepared.
- No Trados server or project features, no team memory.
- No `.sdltm` files directly: export to TMX first.

## If a file does not import back
Tell us. It is the most important bug we can get. See [My file didn't reimport](reimport-help.md).

Trados is a trademark of RWS. Twofold is not affiliated with RWS.
