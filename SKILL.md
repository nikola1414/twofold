---
name: twofold
description: Translate bilingual files (XLIFF 1.2/2.x, SDLXLIFF, MQXLIFF) and Trados SDLPPX packages with Twofold over MCP. Agents write drafts only; the human translator confirms.
---

# Twofold for agents

Twofold is a local translation workbench. Over MCP (`twofold mcp`) an agent can open a
bilingual file or a Trados package, read segments, look up translation memory and glossary, write draft
translations, run QA and export the file. An agent can never confirm a segment: every
agent write is stored as `draft`, and the human translator confirms in Twofold.

Start the server: `twofold mcp [--tm <name>] [--term <glossary.tbx|.csv>] [--styleguide <notes.md>]`.
`--tm` names a memory created with `twofold tm import <file.tmx> --name <name>`.

## Workflow

1. `project_open` with the file path (`.xlf`, `.xliff`, `.sdlxliff`, `.mqxliff`) or a Trados
   package (`.sdlppx`). Read the summary: files, languages and segment counts by state.
   In a package, segment ids are `<file number>:<id>`, for example `2:5` is segment 5 of
   the second file in the summary's `files` list.
2. Read the resource `twofold://styleguide` (the translator's notes) if it is not empty.
3. `segments_query` with `{"filter": {"state": "new"}}` to find untranslated segments.
   Page with `offset` and `limit` (default 50).
4. For each segment, `tm_lookup` with its `segment_id`. Use a 100 or 101 match as is.
   Use fuzzy matches (75-99) as a base and follow the word `diff`. Use the glossary
   `terms`; never use a term marked `forbidden`.
5. `segments_write` with a batch of translations: `{"tx": [{"id": "...", "target": "..."}]}`.
   The batch is one transaction. It fails as a whole if any segment is locked or
   confirmed. The result has the `tx_id` and the QA issues of the written segments.
6. Fix every issue with severity `blocker` by writing the segment again. Look at warnings.
7. `qa_run` for the whole file. Blockers must be 0.
8. `export` to a new path. For a package, export to a `.sdlrpx` return package: only the
   files you changed are replaced, everything else is copied byte for byte. It refuses
   while blockers exist; do not pass `force` unless the human asked for it. It never
   writes over the source package, and backs up any existing file at the destination.
9. Tell the human which segments you wrote and which QA warnings remain. They review and
   confirm.

Made a bad batch? `undo` with its `tx_id`. Undo is refused if a segment changed after it.

## Tools

The server has exactly these 7 tools:

- `project_open`: open a file or SDLPPX package; returns the summary.
- `segments_query`: list segments; filter by `state`, `text`, `qa_code`, `min_match`.
- `tm_lookup`: memory matches (score, source, target, word diff) and glossary hits, for `text` or `segment_id`.
- `segments_write`: write targets as one draft transaction; returns `tx_id` and QA issues.
- `qa_run`: QA issues grouped by code, and the blocker count; optional `scope` of segment ids.
- `undo`: roll back an agent transaction by `tx_id`.
- `export`: write the file (or the SDLRPX for a package) to `dest`; refuses on blockers unless `force`.

Resources: `twofold://project/summary` and `twofold://styleguide`.

## Inline tags

Formatting and placeholders appear as tags with the ids of the source segment:

- `{1}` opens a tag pair, `{/1}` closes it.
- `{3/}` is a standalone tag (line break, placeholder, image).

Keep every source tag in the target, each exactly once, with pairs properly nested. Tags
may move with the word order. A missing, extra or badly nested tag is a QA blocker.
`crates/twofold-mcp/tags.gbnf` is a GBNF grammar for this syntax, for models that support
constrained output. Text in braces that is not one of the source's tags stays literal text.

## QA codes

Blockers: `tag-missing`, `tag-extra`, `tag-nesting` (tag problems), `term-forbidden`.
Warnings: `tag-order`, `number-missing`, `number-extra`, `untranslated`, `same-as-source`,
`double-space`, `leading-space`, `trailing-space`, `end-punctuation`, `term-missing`,
`length`, `inconsistent`.
