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
