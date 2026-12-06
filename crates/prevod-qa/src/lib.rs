//! prevod-qa: QA checks as pure functions (architecture 4.6).
//!
//! `check(source, target, ctx)` returns every issue for one segment.
//! Version 1 so far: tag mismatch/order and number mismatch.

use std::collections::HashMap;
use std::ops::Range;

use prevod_core::{RichText, Run, TagKind};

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
}

pub fn check(source: &RichText, target: &RichText, ctx: &Ctx) -> Vec<Issue> {
    let mut out = tags(source, target);
    out.extend(numbers(source, target, ctx));
    out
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
        }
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
