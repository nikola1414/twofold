# Synthetic corpus

Hand-designed test files, no customer data. Regenerate with
`python corpus/gen/gen_xliff12.py` (writes exact bytes). `corpus/.gitattributes`
marks everything `-text` so git never rewrites line endings or BOMs.

## xliff12/

| File | Covers |
|---|---|
| 01-basic.xlf | Minimal file, translated and needs-translation states |
| 02-nested-tags.xlf | Nested `<g>`, `<x/>`, `<bpt>/<ept>`, `<ph>`, `<it>`; one unit without target |
| 03-empty-targets.xlf | Empty `<target></target>` and self-closing `<target/>` |
| 04-missing-targets.xlf | Units with no `<target>` element |
| 05-locked.xlf | `translate="no"`, `sdl:locked`, `state="final"` |
| 06-notes.xlf | Multiple `<note>`, `from` attr, entity in note, `maxwidth` length limit |
| 07-cjk.xlf | Japanese, Chinese, Korean targets |
| 08-rtl.xlf | Arabic and Hebrew targets, bidi text around a tag |
| 09-emoji.xlf | Emoji, ZWJ sequence, flag (astral plane characters) |
| 10-crlf.xlf | CRLF line endings throughout |
| 11-bom.xlf | UTF-8 BOM at file start |
| 12-large.xlf | 2500 units with tags and numbers (1000.5 vs 1000,5), every third without target |
| 13-entities-cdata.xlf | Named and numeric entities, CDATA, XML comment between units |

All other files use LF line endings and no BOM.

## sdlxliff/

Regenerate with `python corpus/gen/gen_sdlxliff.py`. Hand-written to the public
SDLXLIFF shape (`seg-source`, `mrk mtype="seg"`, `sdl:seg-defs`); no Trados output.

| File | Covers |
|---|---|
| 01-conf-levels.sdlxliff | No conf (new), Draft, Translated, ApprovedTranslation, ApprovedSignOff, RejectedTranslation; percent/origin attrs |
| 02-multi-segment.sdlxliff | One trans-unit with three segments, one empty self-closing target mrk, locale numbers |
| 03-tags-locked.sdlxliff | Segment mrks nested inside `<g>`, inline `<x/>`/`<g>`, `locked="true"`, `sdl:seg` with `sdl:value` children |
| 04-crlf-bom.sdlxliff | CRLF line endings and UTF-8 BOM |

## pkg/

Regenerate with `python corpus/gen/gen_pkg.py` (after `gen_sdlxliff.py`). Fixed timestamps, reproducible.

| File | Covers |
|---|---|
| sample.sdlppx | SDLPPX-shaped zip: stand-in `.sdlproj` (not a Trados file), `de-DE/` directory entry, the four SDLXLIFF corpus files (deflated), a stored entry, a non-ASCII entry name, an archive comment |

## xliff2/

Regenerate with `python corpus/gen/gen_xliff2.py`.

| File | Covers |
|---|---|
| 01-states.xlf | `state` initial/translated/reviewed/final/absent on `<segment>`, missing and empty `<target/>`, a foreign `subState` |
| 02-multi-segment.xlf | One unit with three segments, an `<ignorable>` between them, a segment without id, locale numbers |
| 03-inline-locked.xlf | `<pc>`, `<ph/>`, `<sc/>`/`<ec/>`, `<mrk>`, `<notes>`, `<originalData>`, `translate="no"` unit, entities and astral characters |
| 04-v21-crlf-bom.xlf | XLIFF 2.1 namespace, CRLF line endings, UTF-8 BOM |

## mqxliff/

Regenerate with `python corpus/gen/gen_mqxliff.py`. Hand-written to the public MQXLIFF shape
(XLIFF 1.2 plus `mq:` attributes); no memoQ output. Status names should be checked against
real memoQ files when available.

| File | Covers |
|---|---|
| 01-statuses.mqxliff | `mq:status` NotStarted/Editing/Pretranslated/ManuallyConfirmed/Reviewer1Confirmed/Rejected/absent, missing target, `mq:percent` |
| 02-tags-locked.mqxliff | `<bpt>/<ept>/<ph>` inline codes, `mq:locked="locked"`, locale numbers |
| 03-crlf-bom.mqxliff | CRLF line endings, UTF-8 BOM, empty target |

## tmx/

Regenerate with `python corpus/gen/gen_tmx.py`. Hand-written TMX 1.4b.

| File | Covers |
|---|---|
| 01-basic.tmx | `x-client`/`client` and `x-domain`/`domain` props, creationdate vs changedate, entities, a unit with no target, source tuv not first |
| 02-tags.tmx | `bpt`/`ept`, `ph` (with nested `sub`), `it`, CJK and emoji, CDATA |
| 03-multilang.tmx | `srclang="*all*"`, three languages in one unit |
| 04-crlf-bom.tmx | CRLF line endings, UTF-8 BOM, script subtag (`sr-Latn-RS`), extra whitespace |
| 05-utf16le-bom.tmx, 06-utf16be-bom.tmx | Same content as 02-tags.tmx in UTF-16 LE / BE with BOM, `encoding="UTF-16"`, CRLF (as Trados exports) |
| 07-utf16le-nobom.tmx | UTF-16 LE without BOM, detected from the declaration |
| 08-lang-variants.tmx | Header `en-US` with tuvs `en-GB`, `en`, `EN-us`; a unit with no English (skipped, counted); a unit with no target (skipped, counted) |
