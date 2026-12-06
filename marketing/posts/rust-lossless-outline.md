# M-011 r/rust post outline: Lossless XLIFF round-tripping in Rust

Status: OUTLINE ONLY. Finish after T-004 is merged; then replace placeholders with real code excerpts and measured numbers. Check r/rust rules live before posting (marketing/channels.md). Post as "I built"; link the repo, not a landing page.

**Title (draft):** Lossless XLIFF round-tripping: patching byte spans instead of re-serializing XML, in Rust

## 1. The problem (short, concrete)
- Translators get XLIFF/SDLXLIFF from agencies and must send it back. The agency's tool (Trados, memoQ) is picky: reordered attributes, changed whitespace, re-encoded entities or a lost BOM can make a reimport fail or show a diff.
- Parse-to-DOM-and-serialize changes bytes you never meant to touch. Show a tiny before/after example of a naive round trip. [EXAMPLE - generate from corpus after T-004]

## 2. The design (architecture 4.3)
- Stream with `quick-xml`, record the byte span of every `<target>` (later: SDLXLIFF `<mrk mtype="seg">` and state attributes).
- Keep the original bytes; on save, splice: `original[..s1.start] + new1 + original[s1.end..s2.start] + ...`.
- Inline tags kept as opaque runs carrying their original bytes, so tags you did not touch come back identical.
- Code excerpt: span recording and the splice function. [CODE - from prevod-xliff after T-004]

## 3. The invariants and how they are tested
- No-op save is byte-identical: CI over every corpus file.
- Editing one segment changes only that span plus the state attribute (structured XML diff).
- Corpus: [CORPUS SIZE AND FORMATS - from PM], covering nested tags, empty/missing targets, CJK, RTL, emoji, CRLF vs LF, BOM, entities/CDATA/comments, a [SEGMENT COUNT]-unit file.
- proptest on random tagged text and fuzz targets so parsers never panic (T-011). [STATUS - from PM]

## 4. What was hard (fill from the coder's notes)
- Candidates: missing `<target>` (where to insert), BOM and CRLF handling, entities vs CDATA, attribute state updates without touching neighbours, empty self-closing `<target/>`. [CONFIRM WITH CODER]

## 5. Numbers (only measured)
- Parse + no-op save time on the large file: [BENCHMARK - not measured yet]
- Test count: [TEST COUNT - from PM]

## 6. What's next and asks
- SDLXLIFF, packages, XLIFF 2.x, MQXLIFF; then TM matching.
- Ask: XLIFF edge cases people have seen break; good first issues link.
- Honest limitations: early, not usable for real jobs yet.

Also post in the Rust Users Forum weekly "What's everyone working on" thread, and a This Week in Rust PR if there is a blog version.
