# 10 good first issue ideas (from architecture 4.6)

Each is one pure function `check(segment, ctx) -> Vec<Issue>` plus unit tests. Open these only after twofold-qa exists (T-006).

1. **Untranslated segment**: target empty or missing while source has text. Warning.
2. **Target same as source**: identical text after trimming; skip numbers-only and tag-only segments. Warning.
3. **Double spaces**: two or more consecutive spaces in target but not in the same place in source. Info, with a suggested fix.
4. **Leading/trailing whitespace mismatch**: target starts or ends with whitespace differently from source. Warning.
5. **End punctuation mismatch**: source ends with . ? ! : and target does not (or differs). Handle CJK full-width marks and Spanish inverted marks. Warning.
6. **Length limit**: target longer than `maxwidth`/`size-unit` from the XLIFF file, when defined. Error.
7. **Inconsistent translations**: same source text, different targets within one file. Warning, lists the other segment ids.
8. **Inconsistent source**: same target used for different sources (reverse of 7). Info.
9. **Forbidden term**: target contains a glossary term marked forbidden. Error. Needs a tiny in-memory glossary fixture until the glossary crate lands.
10. **Missing term**: source contains a glossary term but target lacks its approved translation (case-insensitive, whole word). Warning.

Not good first issues (need maintainers): tag mismatch/order and number locale formats (already T-006), spelling via Hunspell (new dependency, packaging questions).
