//! Fuzzy match scoring (architecture 4.4): word-level Levenshtein on a 0-100 scale,
//! penalties, match bands and a word diff.

use twofold_core::{RichText, Run};
use unicode_segmentation::UnicodeSegmentation;

/// Matches under this score are not shown by default.
pub const MIN_SCORE: u8 = 75;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Band {
    /// 101: exact text and the same context (previous/next source).
    Context,
    /// 100: exact text.
    Exact,
    /// 95-99.
    High,
    /// 85-94.
    Mid,
    /// 75-84.
    Low,
}

impl Band {
    /// The band of a score, `None` under [`MIN_SCORE`].
    pub fn of(score: u8) -> Option<Band> {
        match score {
            101.. => Some(Band::Context),
            100 => Some(Band::Exact),
            95..=99 => Some(Band::High),
            85..=94 => Some(Band::Mid),
            75..=84 => Some(Band::Low),
            _ => None,
        }
    }
}

/// One step of the word diff from the memory source to the query.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Diff {
    Same(String),
    /// In the query, not in the memory source.
    Added(String),
    /// In the memory source, not in the query.
    Removed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Match {
    /// 0 to 101.
    pub score: u8,
    pub band: Option<Band>,
    pub diff: Vec<Diff>,
}

#[derive(Debug, Clone, PartialEq)]
enum Tok {
    Word(String),
    Num(String),
    Punct(String),
    Tag,
}

fn is_cjk(c: char) -> bool {
    matches!(c as u32,
        0x1100..=0x11FF | 0x2E80..=0x9FFF | 0xA960..=0xA97F | 0xAC00..=0xD7FF
        | 0xF900..=0xFAFF | 0xFF66..=0xFF9F | 0x20000..=0x3FFFF)
}

fn classify(s: &str) -> Tok {
    let c = s.chars().next().unwrap_or(' ');
    if c.is_numeric() {
        Tok::Num(s.to_string())
    } else if c.is_alphanumeric() {
        Tok::Word(s.to_string())
    } else {
        Tok::Punct(s.to_string())
    }
}

/// Words via UAX 29 word bounds; Chinese, Japanese and Korean by character.
fn tokens(rt: &RichText) -> Vec<Tok> {
    let mut out = Vec::new();
    for run in rt {
        match run {
            Run::Tag { .. } => out.push(Tok::Tag),
            Run::Text(t) => {
                for w in t.split_word_bounds() {
                    if w.trim().is_empty() {
                        continue;
                    }
                    if w.chars().any(is_cjk) {
                        out.extend(w.chars().map(|c| classify(c.encode_utf8(&mut [0; 4]))));
                    } else {
                        out.push(classify(w));
                    }
                }
            }
        }
    }
    out
}

/// Levenshtein key: lowercased words, numbers as placeholders. Tags and punctuation
/// only cost their penalties.
fn key(toks: &[Tok]) -> Vec<(String, String)> {
    toks.iter()
        .filter_map(|t| match t {
            Tok::Word(w) => Some((w.to_lowercase(), w.clone())),
            Tok::Num(n) => Some(("#".into(), n.clone())),
            _ => None,
        })
        .collect()
}

/// Positions of tags, as the number of key tokens before each.
fn tag_positions(toks: &[Tok]) -> Vec<usize> {
    let mut words = 0;
    let mut out = Vec::new();
    for t in toks {
        match t {
            Tok::Tag => out.push(words),
            Tok::Word(_) | Tok::Num(_) => words += 1,
            Tok::Punct(_) => {}
        }
    }
    out
}

fn numbers(toks: &[Tok]) -> Vec<&str> {
    toks.iter()
        .filter_map(|t| match t {
            Tok::Num(n) => Some(n.as_str()),
            _ => None,
        })
        .collect()
}

/// Scores a memory source against the query segment. `same_context` means the
/// previous and next source segments match the memory entry's context.
pub fn score(query: &RichText, tm_source: &RichText, same_context: bool) -> Match {
    let (q, m) = (tokens(query), tokens(tm_source));
    let (qk, mk) = (key(&q), key(&m));

    // Edit distance table over the key tokens.
    let (n, k) = (mk.len(), qk.len());
    let mut d = vec![vec![0usize; k + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    d[0] = (0..=k).collect();
    for i in 1..=n {
        for j in 1..=k {
            let sub = usize::from(mk[i - 1].0 != qk[j - 1].0);
            d[i][j] = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + sub);
        }
    }

    // Backtrace into a word diff.
    let mut diff = Vec::new();
    let (mut i, mut j) = (n, k);
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && mk[i - 1].0 == qk[j - 1].0 && d[i][j] == d[i - 1][j - 1] {
            diff.push(Diff::Same(qk[j - 1].1.clone()));
            i -= 1;
            j -= 1;
        } else if i > 0 && d[i][j] == d[i - 1][j] + 1 {
            diff.push(Diff::Removed(mk[i - 1].1.clone()));
            i -= 1;
        } else if j > 0 && (i == 0 || d[i][j] == d[i][j - 1] + 1) {
            diff.push(Diff::Added(qk[j - 1].1.clone()));
            j -= 1;
        } else if i > 0 && j > 0 && d[i][j] == d[i - 1][j - 1] + 1 {
            diff.push(Diff::Added(qk[j - 1].1.clone()));
            diff.push(Diff::Removed(mk[i - 1].1.clone()));
            i -= 1;
            j -= 1;
        } else {
            unreachable!("edit distance backtrace");
        }
    }
    diff.reverse();

    let score = if q == m {
        if same_context { 101 } else { 100 }
    } else {
        let len = n.max(k);
        let base = if len == 0 {
            100
        } else {
            (100.0 * (1.0 - d[n][k] as f64 / len as f64)).round() as i32
        };
        let tag_diff = tag_positions(&q) != tag_positions(&m);
        let num_diff = numbers(&q) != numbers(&m);
        let words_same = d[n][k] == 0 && !tag_diff && !num_diff;
        let penalty = i32::from(tag_diff) + i32::from(num_diff) + i32::from(words_same);
        (base.min(99) - penalty).max(0) as u8
    };
    Match {
        score,
        band: Band::of(score),
        diff,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use twofold_core::TagKind;

    fn rt(s: &str) -> RichText {
        // `{}` is an inline tag.
        let mut out = Vec::new();
        for (i, part) in s.split("{}").enumerate() {
            if i > 0 {
                out.push(Run::Tag {
                    id: i.to_string(),
                    kind: TagKind::Standalone,
                    original_xml: b"<ph/>".to_vec(),
                });
            }
            if !part.is_empty() {
                out.push(Run::Text(part.into()));
            }
        }
        out
    }

    #[test]
    fn scores_and_bands() {
        let ten = "one two three four five six seven eight nine ten";
        let cases: &[(&str, &str, bool, u8)] = &[
            ("Open the file.", "Open the file.", true, 101),
            ("Open the file.", "Open the file.", false, 100),
            // case only, punctuation only
            ("Open the File.", "Open the file.", false, 98),
            ("Open the file!", "Open the file.", false, 98),
            // number differs: 99 cap, -1
            ("Copy 5 files.", "Copy 6 files.", false, 98),
            // tag differs: 99 cap, -1
            ("Open {}the file.", "Open the file.", false, 98),
            // one word of ten changed: 90
            (
                "one two three four five six seven eight nine eleven",
                ten,
                false,
                90,
            ),
            // two of ten: 80; three of ten: 70
            (
                "one two three four five six seven eight zero eleven",
                ten,
                false,
                80,
            ),
            (
                "one two three four five six seven nil zero eleven",
                ten,
                false,
                70,
            ),
            // CJK by character: 1 of 5 differs
            ("我打开文件", "我关开文件", false, 80),
            ("ファイルを開く", "ファイルを開く", false, 100),
        ];
        for &(q, m, ctx, want) in cases {
            let got = score(&rt(q), &rt(m), ctx);
            assert_eq!(got.score, want, "{q:?} vs {m:?}");
            assert_eq!(got.band, Band::of(want));
        }
    }

    #[test]
    fn band_edges() {
        let cases = [
            (101, Some(Band::Context)),
            (100, Some(Band::Exact)),
            (99, Some(Band::High)),
            (95, Some(Band::High)),
            (94, Some(Band::Mid)),
            (85, Some(Band::Mid)),
            (84, Some(Band::Low)),
            (75, Some(Band::Low)),
            (74, None),
            (0, None),
        ];
        for (s, b) in cases {
            assert_eq!(Band::of(s), b, "{s}");
        }
    }

    #[test]
    fn word_diff() {
        let m = score(&rt("Open the new file"), &rt("Open the file now"), false);
        assert_eq!(
            m.diff,
            vec![
                Diff::Same("Open".into()),
                Diff::Same("the".into()),
                Diff::Added("new".into()),
                Diff::Same("file".into()),
                Diff::Removed("now".into()),
            ]
        );
        assert_eq!(m.score, 50);
    }
}
