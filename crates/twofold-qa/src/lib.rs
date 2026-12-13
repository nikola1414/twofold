//! twofold-qa: QA checks as pure functions (architecture 4.6).
//!
//! `check(source, target, ctx)` returns every issue for one segment.
//! Version 1 set except spelling. `inconsistent` and `length` need more than one
//! segment's runs, so callers run them separately.

use std::collections::HashMap;
use std::ops::Range;

use twofold_core::{RichText, Run, TagKind};

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Severity {
    Warning,
    /// Blocks export (architecture 5.1).
    Blocker,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Issue {
    pub code: &'static str,
    pub severity: Severity,
    /// Index range into the target runs, when the issue points at specific runs.
    pub span: Option<Range<usize>>,
    pub message: String,
    pub suggestion: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct Ctx {
    pub src_lang: String,
    pub tgt_lang: String,
    /// Glossary for the term checks; empty means no term checks.
    pub terms: twofold_term::Termbase,
}

/// Per-segment checks. An empty target only reports `untranslated`.
pub fn check(source: &RichText, target: &RichText, ctx: &Ctx) -> Vec<Issue> {
    if text(target).trim().is_empty() {
        return untranslated(source);
    }
    let mut out = tags(source, target);
    out.extend(numbers(source, target, ctx));
    out.extend(same_as_source(source, target));
    out.extend(spaces(source, target));
    out.extend(end_punctuation(source, target));
    out.extend(terms(source, target, ctx));
    out
}

/// Plain text of the runs, tags dropped.
pub fn text(rt: &RichText) -> String {
    rt.iter()
        .filter_map(|r| match r {
            Run::Text(t) => Some(t.as_str()),
            Run::Tag { .. } => None,
        })
        .collect()
}

pub fn untranslated(source: &RichText) -> Vec<Issue> {
    if text(source).trim().is_empty() {
        return vec![];
    }
    vec![issue(
        "untranslated",
        Severity::Warning,
        "segment is not translated".into(),
    )]
}

/// Target identical to a source that has letters (codes and numbers may stay as is).
pub fn same_as_source(source: &RichText, target: &RichText) -> Vec<Issue> {
    let (s, t) = (text(source), text(target));
    if s.trim() == t.trim() && s.chars().any(char::is_alphabetic) {
        return vec![issue(
            "same-as-source",
            Severity::Warning,
            "target is the same as the source".into(),
        )];
    }
    vec![]
}

/// Double spaces in the target; leading/trailing whitespace that differs from the source.
pub fn spaces(source: &RichText, target: &RichText) -> Vec<Issue> {
    let (s, t) = (text(source), text(target));
    let mut out = Vec::new();
    if t.contains("  ") && !s.contains("  ") {
        out.push(Issue {
            suggestion: Some("use one space".into()),
            ..issue(
                "double-space",
                Severity::Warning,
                "target has a double space".into(),
            )
        });
    }
    let lead = |x: &str| x.len() - x.trim_start().len();
    let trail = |x: &str| x.len() - x.trim_end().len();
    if (lead(&s) > 0) != (lead(&t) > 0) {
        out.push(issue(
            "leading-space",
            Severity::Warning,
            "leading whitespace differs from the source".into(),
        ));
    }
    if (trail(&s) > 0) != (trail(&t) > 0) {
        out.push(issue(
            "trailing-space",
            Severity::Warning,
            "trailing whitespace differs from the source".into(),
        ));
    }
    out
}

/// Final punctuation mark, with full-width CJK forms folded to ASCII.
fn end_mark(t: &str) -> Option<char> {
    let c = t.trim_end().chars().last()?;
    let c = match c {
        '\u{3002}' | '\u{ff0e}' => '.',
        '\u{ff01}' => '!',
        '\u{ff1f}' => '?',
        '\u{ff1a}' => ':',
        '\u{ff1b}' => ';',
        '\u{2026}' => '.',
        c => c,
    };
    matches!(c, '.' | '!' | '?' | ':' | ';').then_some(c)
}

pub fn end_punctuation(source: &RichText, target: &RichText) -> Vec<Issue> {
    let (s, t) = (end_mark(&text(source)), end_mark(&text(target)));
    if s == t {
        return vec![];
    }
    let show = |c: Option<char>| c.map_or("none".to_string(), |c| format!("'{c}'"));
    vec![Issue {
        suggestion: s.map(|c| format!("end with '{c}'")),
        ..issue(
            "end-punctuation",
            Severity::Warning,
            format!("source ends with {}, target with {}", show(s), show(t)),
        )
    }]
}

/// Missing term: a source term is in the glossary, but none of its allowed target terms
/// is in the target. Forbidden term: the target uses a term marked forbidden (blocker).
pub fn terms(source: &RichText, target: &RichText, ctx: &Ctx) -> Vec<Issue> {
    let tb = &ctx.terms;
    if tb.concepts.is_empty() {
        return vec![];
    }
    let (s, t) = (text(source), text(target));
    let found = tb.lookup(&t, &ctx.tgt_lang, &ctx.src_lang);
    let mut out = Vec::new();
    for h in tb.lookup(&s, &ctx.src_lang, &ctx.tgt_lang) {
        let allowed: Vec<&str> = h
            .targets
            .iter()
            .filter(|x| !x.forbidden)
            .map(|x| x.text.as_str())
            .collect();
        if !allowed.is_empty() && !found.iter().any(|f| allowed.contains(&f.source.as_str())) {
            out.push(Issue {
                suggestion: Some(format!("use {}", allowed.join(" or "))),
                ..issue(
                    "term-missing",
                    Severity::Warning,
                    format!(
                        "term '{}' is not translated with the glossary term",
                        h.source
                    ),
                )
            });
        }
    }
    for f in found.iter().filter(|f| f.forbidden) {
        out.push(issue(
            "term-forbidden",
            Severity::Blocker,
            format!("forbidden term '{}' in the target", &t[f.span.0..f.span.1]),
        ));
    }
    out
}

/// A Hunspell pair: `x.dic` with `x.aff` next to it.
pub fn load_dictionary(dic: &std::path::Path) -> Result<spellbook::Dictionary, String> {
    let read = |p: &std::path::Path| {
        std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
    };
    spellbook::Dictionary::new(&read(&dic.with_extension("aff"))?, &read(dic)?)
        .map_err(|e| format!("{}: {e}", dic.display()))
}

/// Words of the target the Hunspell dictionary does not know. Words with digits are
/// skipped (codes, versions). The user supplies the dictionary; none ship with Twofold.
pub fn spelling(target: &RichText, dict: &spellbook::Dictionary) -> Vec<Issue> {
    use unicode_segmentation::UnicodeSegmentation;
    let t = text(target);
    let mut out = Vec::new();
    for w in t.unicode_words() {
        if w.chars().any(|c| c.is_numeric()) || dict.check(w) {
            continue;
        }
        let mut sugg = Vec::new();
        dict.suggest(w, &mut sugg);
        out.push(Issue {
            suggestion: sugg.into_iter().next(),
            ..issue(
                "spelling",
                Severity::Warning,
                format!("'{w}' may be misspelled"),
            )
        });
    }
    out
}

/// Target longer than the limit the file sets, in characters.
pub fn length(target: &RichText, max: usize) -> Vec<Issue> {
    let n = text(target).chars().count();
    if n <= max {
        return vec![];
    }
    vec![issue(
        "length",
        Severity::Warning,
        format!("target has {n} characters, the limit is {max}"),
    )]
}

/// Same source text (whitespace and case kept) translated in different ways. Takes
/// (segment id, source, target) for a whole file; returns one issue per segment
/// involved, keyed by its id.
pub fn inconsistent<'a>(
    segments: impl IntoIterator<Item = (&'a str, &'a RichText, &'a RichText)>,
) -> Vec<(&'a str, Issue)> {
    let segs: Vec<(&str, String, String)> = segments
        .into_iter()
        .map(|(id, s, t)| (id, text(s).trim().to_string(), text(t).trim().to_string()))
        .filter(|(_, _, t)| !t.is_empty())
        .collect();
    let mut first: HashMap<&str, &str> = HashMap::new();
    let mut mixed = std::collections::HashSet::new();
    for (_, s, t) in &segs {
        if *first.entry(s).or_insert(t) != t.as_str() {
            mixed.insert(s.as_str());
        }
    }
    segs.iter()
        .filter(|(_, s, _)| mixed.contains(s.as_str()))
        .map(|(id, s, _)| {
            (
                *id,
                issue(
                    "inconsistent",
                    Severity::Warning,
                    format!("'{s}' is translated in different ways in this file"),
                ),
            )
        })
        .collect()
}

fn issue(code: &'static str, severity: Severity, message: String) -> Issue {
    Issue {
        code,
        severity,
        span: None,
        message,
        suggestion: None,
    }
}

type TagKey<'a> = (TagKind, &'a str);

fn tag_seq(rt: &RichText) -> Vec<(usize, TagKey<'_>)> {
    rt.iter()
        .enumerate()
        .filter_map(|(i, r)| match r {
            Run::Tag { id, kind, .. } => Some((i, (*kind, id.as_str()))),
            Run::Text(_) => None,
        })
        .collect()
}

fn label((kind, id): TagKey) -> String {
    match kind {
        TagKind::Open => format!("{{{id}}}"),
        TagKind::Close if id.is_empty() => "{/}".to_string(),
        TagKind::Close => format!("{{/{id}}}"),
        TagKind::Standalone => format!("{{{id}/}}"),
    }
}

/// Tag checks. Missing, extra or badly nested tags are blockers; the same tags
/// in a different order is a warning (word order legitimately moves tags).
pub fn tags(source: &RichText, target: &RichText) -> Vec<Issue> {
    let src = tag_seq(source);
    let tgt = tag_seq(target);
    let mut counts: HashMap<TagKey, i32> = HashMap::new();
    for (_, k) in &src {
        *counts.entry(*k).or_default() += 1;
    }
    for (_, k) in &tgt {
        *counts.entry(*k).or_default() -= 1;
    }
    let mut out = Vec::new();
    let mut diff: Vec<_> = counts.into_iter().filter(|(_, n)| *n != 0).collect();
    diff.sort_by_key(|(k, _)| (k.1, k.0 as u8));
    for (k, n) in diff {
        let (code, what) = if n > 0 {
            ("tag-missing", "missing from")
        } else {
            ("tag-extra", "not in source but in")
        };
        out.push(Issue {
            suggestion: (n > 0).then(|| format!("insert {}", label(k))),
            ..issue(
                code,
                Severity::Blocker,
                format!("tag {} {what} target", label(k)),
            )
        });
    }

    // Nesting: every close must match the innermost open tag.
    let mut stack: Vec<&str> = Vec::new();
    for (i, (kind, id)) in &tgt {
        match kind {
            TagKind::Open => stack.push(id),
            TagKind::Close => {
                let ok = match stack.pop() {
                    Some(open) => id.is_empty() || *id == open,
                    None => false,
                };
                if !ok {
                    out.push(Issue {
                        span: Some(*i..*i + 1),
                        ..issue(
                            "tag-nesting",
                            Severity::Blocker,
                            format!(
                                "closing tag {} does not match an open tag",
                                label((*kind, id))
                            ),
                        )
                    });
                }
            }
            TagKind::Standalone => {}
        }
    }
    if !stack.is_empty() {
        out.push(issue(
            "tag-nesting",
            Severity::Blocker,
            format!("{} tag(s) left open in target", stack.len()),
        ));
    }

    if out.is_empty() && src.iter().map(|t| t.1).ne(tgt.iter().map(|t| t.1)) {
        out.push(issue(
            "tag-order",
            Severity::Warning,
            "tags are in a different order than in the source".into(),
        ));
    }
    out
}

/// Languages that write 1.000,5 (comma decimal). Everything else uses 1,000.5.
// ponytail: language-prefix list; use CLDR data if a locale is ever wrong here.
const COMMA_DECIMAL: &[&str] = &[
    "bg", "bs", "ca", "cs", "da", "de", "el", "es", "et", "fi", "fr", "hr", "hu", "id", "is", "it",
    "lt", "lv", "mk", "nb", "nl", "nn", "no", "pl", "pt", "ro", "ru", "sk", "sl", "sq", "sr", "sv",
    "tr", "uk", "vi",
];

/// ISO 639-2 codes (both B and T forms) for the same languages; memoQ writes these ("ger", "fre").
const COMMA_DECIMAL_3: &[&str] = &[
    "bul", "bos", "cat", "ces", "cze", "dan", "deu", "ger", "ell", "gre", "spa", "est", "fin",
    "fra", "fre", "hrv", "hun", "ind", "isl", "ice", "ita", "lit", "lav", "mkd", "mac", "nob",
    "nld", "dut", "nno", "nor", "pol", "por", "ron", "rum", "rus", "slk", "slo", "slv", "sqi",
    "alb", "srp", "swe", "tur", "ukr", "vie",
];

fn decimal_sep(lang: &str) -> char {
    let base = lang
        .split(['-', '_'])
        .next()
        .unwrap_or("")
        .to_ascii_lowercase();
    if COMMA_DECIMAL.contains(&base.as_str()) || COMMA_DECIMAL_3.contains(&base.as_str()) {
        ','
    } else {
        '.'
    }
}

/// Numbers in text, normalized to plain digits with `.` as decimal point.
pub fn extract_numbers(rt: &RichText, decimal: char) -> Vec<String> {
    let mut out = Vec::new();
    for run in rt {
        let Run::Text(t) = run else { continue };
        let chars: Vec<char> = t.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            if !chars[i].is_ascii_digit() {
                i += 1;
                continue;
            }
            let start = i;
            // Digits with single inner separators: 1,000.5 / 1.000,5 / 10 000 (nbsp, thin space).
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || matches!(chars[i], '.' | ',' | '\u{a0}' | '\u{202f}' | '\'')
                        && chars.get(i + 1).is_some_and(|c| c.is_ascii_digit()))
            {
                i += 1;
            }
            out.push(normalize(&chars[start..i], decimal));
        }
    }
    out.sort();
    out
}

fn normalize(tok: &[char], decimal: char) -> String {
    let has_dot = tok.contains(&'.');
    let has_comma = tok.contains(&',');
    // With both separators the last one is the decimal point, whatever the locale.
    let dec = if has_dot && has_comma {
        *tok.iter().rev().find(|c| matches!(c, '.' | ',')).unwrap()
    } else {
        decimal
    };
    let mut s: String = tok
        .iter()
        .filter_map(|&c| match c {
            c if c.is_ascii_digit() => Some(c),
            c if c == dec => Some('.'),
            _ => None,
        })
        .collect();
    if s.contains('.') {
        s = s.trim_end_matches('0').trim_end_matches('.').to_string();
    }
    let t = s.trim_start_matches('0');
    if t.is_empty() || t.starts_with('.') {
        format!("0{t}")
    } else {
        t.to_string()
    }
}

pub fn numbers(source: &RichText, target: &RichText, ctx: &Ctx) -> Vec<Issue> {
    let mut src = extract_numbers(source, decimal_sep(&ctx.src_lang));
    let tgt = extract_numbers(target, decimal_sep(&ctx.tgt_lang));
    let mut extra = Vec::new();
    for n in tgt {
        match src.iter().position(|s| *s == n) {
            Some(p) => {
                src.remove(p);
            }
            None => extra.push(n),
        }
    }
    let mut out = Vec::new();
    for n in src {
        out.push(Issue {
            suggestion: Some(format!("add {n}")),
            ..issue(
                "number-missing",
                Severity::Warning,
                format!("number {n} from the source is not in the target"),
            )
        });
    }
    for n in extra {
        out.push(issue(
            "number-extra",
            Severity::Warning,
            format!("number {n} in the target is not in the source"),
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> Run {
        Run::Text(s.into())
    }
    fn tag(kind: TagKind, id: &str) -> Run {
        Run::Tag {
            id: id.into(),
            kind,
            original_xml: vec![],
        }
    }
    fn codes(v: &[Issue]) -> Vec<&str> {
        v.iter().map(|i| i.code).collect()
    }
    fn ctx(src: &str, tgt: &str) -> Ctx {
        Ctx {
            src_lang: src.into(),
            tgt_lang: tgt.into(),
            ..Ctx::default()
        }
    }

    #[test]
    fn untranslated_and_same() {
        let c = ctx("en", "de");
        assert_eq!(
            codes(&check(&vec![t("Hi.")], &vec![], &c)),
            ["untranslated"]
        );
        assert_eq!(
            codes(&check(&vec![t("Hi.")], &vec![t(" ")], &c)),
            ["untranslated"]
        );
        assert!(check(&vec![], &vec![], &c).is_empty());
        assert_eq!(
            codes(&same_as_source(&vec![t("Hi.")], &vec![t("Hi.")])),
            ["same-as-source"]
        );
        assert!(same_as_source(&vec![t("4.2")], &vec![t("4.2")]).is_empty());
    }

    #[test]
    fn whitespace() {
        let s = vec![t("A b.")];
        assert_eq!(codes(&spaces(&s, &vec![t("A  b.")])), ["double-space"]);
        assert_eq!(codes(&spaces(&s, &vec![t(" A b.")])), ["leading-space"]);
        assert_eq!(codes(&spaces(&s, &vec![t("A b. ")])), ["trailing-space"]);
        assert!(spaces(&vec![t(" A ")], &vec![t(" B ")]).is_empty());
    }

    #[test]
    fn end_punct() {
        let p = |s: &str, t2: &str| codes(&end_punctuation(&vec![t(s)], &vec![t(t2)])).len();
        assert_eq!(p("Open.", "Öffnen."), 0);
        assert_eq!(p("Open.", "开。"), 0);
        assert_eq!(p("Open?", "Öffnen."), 1);
        assert_eq!(p("Open", "Öffnen."), 1);
        assert_eq!(p("Open.", "Öffnen"), 1);
    }

    #[test]
    fn term_checks() {
        let mut c = ctx("en", "de");
        c.terms = twofold_term::Termbase::from_csv(
            "en,de,forbidden
file,Datei,
file,File,yes
",
        )
        .unwrap();
        let s = vec![t("Open the files.")];
        assert!(terms(&s, &vec![t("Die Dateien öffnen.")], &c).is_empty());
        assert_eq!(
            codes(&terms(&s, &vec![t("Das Dokument öffnen.")], &c)),
            ["term-missing"]
        );
        let f = terms(&s, &vec![t("Das File öffnen.")], &c);
        assert_eq!(codes(&f), ["term-missing", "term-forbidden"]);
        assert_eq!(f[1].severity, Severity::Blocker);
        assert!(terms(&s, &vec![t("x")], &ctx("en", "de")).is_empty());
    }

    #[test]
    fn spelling_check() {
        let aff = "SET UTF-8
TRY esianrtolcdugmphbyfvkwz
";
        let dic = "3
hello
world
file
";
        let d = spellbook::Dictionary::new(aff, dic).unwrap();
        assert!(spelling(&vec![t("Hello world 4x4.")], &d).is_empty());
        let i = spelling(&vec![t("Hello wrld.")], &d);
        assert_eq!(codes(&i), ["spelling"]);
        assert_eq!(i[0].suggestion.as_deref(), Some("world"));
    }

    #[test]
    fn length_limit() {
        assert!(length(&vec![t("12345")], 5).is_empty());
        assert_eq!(codes(&length(&vec![t("123456")], 5)), ["length"]);
    }

    #[test]
    fn inconsistency() {
        let (a, b, x, y) = (
            vec![t("Save")],
            vec![t("Close")],
            vec![t("Speichern")],
            vec![t("Sichern")],
        );
        let segs = [("1", &a, &x), ("2", &b, &x), ("3", &a, &y), ("10", &a, &x)];
        let ids: Vec<&str> = inconsistent(segs).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, ["1", "3", "10"]);
    }

    #[test]
    fn tags_ok() {
        let s = vec![
            t("a "),
            tag(TagKind::Open, "1"),
            t("b"),
            tag(TagKind::Close, ""),
            tag(TagKind::Standalone, "2"),
        ];
        assert!(tags(&s, &s.clone()).is_empty());
    }

    #[test]
    fn tag_missing_and_extra_are_blockers() {
        let s = vec![tag(TagKind::Standalone, "1"), t("x")];
        let tg = vec![t("x"), tag(TagKind::Standalone, "9")];
        let r = tags(&s, &tg);
        assert_eq!(codes(&r), ["tag-missing", "tag-extra"]);
        assert!(r.iter().all(|i| i.severity == Severity::Blocker));
        assert_eq!(r[0].suggestion.as_deref(), Some("insert {1/}"));
    }

    #[test]
    fn tag_nesting_is_blocker() {
        let s = vec![
            tag(TagKind::Open, "1"),
            tag(TagKind::Open, "2"),
            tag(TagKind::Close, "2"),
            tag(TagKind::Close, "1"),
        ];
        let tg = vec![
            tag(TagKind::Open, "1"),
            tag(TagKind::Open, "2"),
            tag(TagKind::Close, "1"),
            tag(TagKind::Close, "2"),
        ];
        let r = tags(&s, &tg);
        assert_eq!(codes(&r), ["tag-nesting", "tag-nesting"]);
        assert_eq!(r[0].span, Some(2..3));
        let close_first = vec![tag(TagKind::Close, ""), tag(TagKind::Open, "1")];
        let src = vec![tag(TagKind::Open, "1"), tag(TagKind::Close, "")];
        assert!(
            tags(&src, &close_first)
                .iter()
                .all(|i| i.code == "tag-nesting")
        );
    }

    #[test]
    fn tag_reorder_is_warning() {
        let s = vec![
            tag(TagKind::Standalone, "1"),
            t(" "),
            tag(TagKind::Standalone, "2"),
        ];
        let tg = vec![
            tag(TagKind::Standalone, "2"),
            t(" "),
            tag(TagKind::Standalone, "1"),
        ];
        let r = tags(&s, &tg);
        assert_eq!(codes(&r), ["tag-order"]);
        assert_eq!(r[0].severity, Severity::Warning);
    }

    #[test]
    fn numbers_locale_formats_match() {
        let c = ctx("en-US", "de-DE");
        assert!(
            numbers(
                &vec![t("Pay 1,000.5 now")],
                &vec![t("Zahlen 1.000,5 jetzt")],
                &c
            )
            .is_empty()
        );
        assert!(numbers(&vec![t("1000.50")], &vec![t("1000,5")], &c).is_empty());
        assert!(
            numbers(
                &vec![t("10,000")],
                &vec![t("10\u{a0}000")],
                &ctx("en", "fr")
            )
            .is_empty()
        );
        assert!(numbers(&vec![t("1.000,5")], &vec![t("1,000.5")], &ctx("de", "en")).is_empty());
        assert!(numbers(&vec![t("v2 and 3")], &vec![t("3 i v2")], &ctx("en", "sr")).is_empty());
    }

    #[test]
    fn three_letter_codes_match_two_letter() {
        for (three, two) in [
            ("ger", "de"),
            ("deu", "de"),
            ("fre", "fr"),
            ("srp", "sr"),
            ("eng", "en"),
            ("jpn", "ja"),
        ] {
            assert_eq!(decimal_sep(three), decimal_sep(two), "{three} vs {two}");
        }
        assert_eq!(decimal_sep("ger"), ',');
        assert_eq!(decimal_sep("eng"), '.');
        // memoQ pair: English source, German target.
        assert!(numbers(&vec![t("1,000.5")], &vec![t("1.000,5")], &ctx("eng", "ger")).is_empty());
    }

    #[test]
    fn numbers_mismatch() {
        let c = ctx("en", "sr");
        let r = numbers(&vec![t("1,000.5 and 7")], &vec![t("1.000 i 8")], &c);
        // sr: "1.000" is one thousand, so 1000.5 is missing, 7 missing, 1000 and 8 extra.
        assert_eq!(
            codes(&r),
            [
                "number-missing",
                "number-missing",
                "number-extra",
                "number-extra"
            ]
        );
        assert!(r[0].message.contains("1000.5"));
    }

    #[test]
    fn check_combines() {
        let s = vec![t("Click "), tag(TagKind::Standalone, "1"), t(" 5 times")];
        let tg = vec![t("Kliknite 6 puta")];
        assert_eq!(
            codes(&check(&s, &tg, &ctx("en", "sr"))),
            ["tag-missing", "number-missing", "number-extra"]
        );
    }
}
