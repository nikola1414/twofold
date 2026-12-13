Title: Lossless XLIFF round-tripping in Rust: patching byte spans instead of re-serializing XML

I built Twofold, an open-source translation workbench in Rust (Tauri app, CLI and MCP server). The design question at its core was interesting enough to write up.

**The problem**

Freelance translators receive bilingual XLIFF files from agencies (Trados SDLXLIFF, memoQ MQXLIFF, plain XLIFF), translate them, and send them back. The agency imports the file into its own tool. If the file comes back with reordered attributes, re-encoded entities, a lost BOM, LF instead of CRLF, or a tag that changed shape, the import can fail or produce a diff someone has to explain.

The obvious approach is to parse the XML into a tree, change the targets, and serialize the tree. That gives you a file that is equivalent as XML, but not byte-identical, and "equivalent" is not what the receiving tool checks. Every serializer makes its own choices about quoting, whitespace, self-closing tags, entity escaping and encoding declarations.

So the rule is stricter: **opening and saving an unchanged file gives back the exact same bytes, and editing one segment changes only that segment's bytes.**

**The design: record spans, splice on save**

1. Parse with `quick-xml` in streaming mode and record the byte range of every target (or, if there is none, the insertion point after `</source>`).
2. Keep the original file bytes.
3. On save, output original bytes up to the first edited span, then the new target, then original bytes up to the next span, and so on.

Where a target lives in the original file:

```rust
enum TargetLoc {
    /// `<target ...>inner</target>`, or `<target .../>` when `inner` is None.
    Element { elem: Range<usize>, start_tag: Range<usize>, inner: Option<Range<usize>>, name: Vec<u8> },
    /// No `<target>`: insert after `</source>` with the source's indentation.
    Missing { at: usize, indent: Vec<u8> },
    /// SDLXLIFF: the target `<mrk mtype="seg">` and its `<sdl:seg>` status element.
    Sdl { mrk: Option<Mrk>, def: Option<Range<usize>> },
}
```

The heart of `save`, once each edit is a `(span, new_bytes)` patch:

```rust
patches.sort_by_key(|p| p.0.start);
let mut out = Vec::with_capacity(self.bytes.len());
let mut pos = 0;
for (span, bytes) in patches {
    if span.start < pos {
        return Err(Error("two edits for one segment".into()));
    }
    out.extend_from_slice(&self.bytes[pos..span.start]);
    out.extend_from_slice(&bytes);
    pos = span.end;
}
out.extend_from_slice(&self.bytes[pos..]);
```

With no edits the loop never runs and the output is the input. The no-op guarantee falls out of the structure instead of depending on a careful serializer.

Details that mattered:

- **Inline tags are opaque.** Formatting codes (`<g>`, `<bpt>`, `<ph>`...) are runs carrying their exact original bytes, copied back verbatim.
- **Only text is escaped.** New text escapes `&`, `<`, `>`; nothing else is rewritten.
- **Status is patched in place.** Only the state attribute (or SDLXLIFF `conf`, memoQ `mq:status`) changes; other attributes, their order and quoting stay.
- **BOM.** `quick-xml` skips a BOM and reports positions after it, so offsets are counted from the real start of the file.
- **Never write broken XML.** When an AI draft drops a closing tag, the writer refuses it instead of emitting `<g>` without `</g>`. A real-model test run found exactly that bug.
- **Real files differ from the spec.** SDLXLIFF `mid` is only unique per trans-unit in some tools, so repeated ids get qualified with the unit id; files without `<sdl:seg-defs>` get their text written and no status.

**How it is tested**

A synthetic corpus (XLIFF 1.2 and 2.x, SDLXLIFF, MQXLIFF, an SDLPPX package) covering nested tags, empty and missing targets, locked units, CJK, RTL, emoji, CRLF, BOM, entities, CDATA and a 2,500-unit file, plus 19 openly licensed files made by real Trados, memoQ and Matecat (credited in the repo). Every file is checked for:

```rust
#[test]
fn noop_save_is_byte_identical() {
    for (path, bytes) in corpus() {
        let doc = Xliff12::parse(bytes.clone()).unwrap();
        assert_eq!(doc.save(&[]).unwrap(), bytes, "{path:?}");
    }
}
```

and an edit test that changes segments one at a time with text that needs escaping, and asserts every patch stays inside that segment's spans and the re-parsed file returns exactly what was written. Malformed input must error, never panic; `proptest` round-trips random tagged text, and there are `cargo fuzz` targets for each parser.

**The translation memory**

Fuzzy matching uses tantivy for candidate retrieval and word-level Levenshtein for scoring. On a synthetic 5M-entry memory: lookup p50 23.8 ms, p95 32.3 ms; 1M entries import in 16.8 s. The benchmark is reproducible from the repo and runs as a regression check in CI.

**What is not proven yet**

Byte-identical output is necessary, not sufficient. Nobody has yet imported a Twofold-saved file back into real Trados or memoQ. If you have a license and ten minutes, that is the most useful test there is.

Code (Apache-2.0): https://github.com/nikola1414/twofold

Which edge cases broke your XML round trips? If you know a nasty file shape, I'll add a synthetic version to the corpus.
