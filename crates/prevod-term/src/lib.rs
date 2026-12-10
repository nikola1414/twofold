//! Terminology (architecture 4.5): TBX (v2 and v3 basic) and CSV import, stem-aware
//! lookup with an exact fallback, forbidden terms.

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};
use rust_stemmers::{Algorithm, Stemmer};
use unicode_segmentation::UnicodeSegmentation;

#[derive(Debug)]
pub struct Error(pub String);

impl<E: std::fmt::Display> From<E> for Error {
    fn from(e: E) -> Self {
        Error(e.to_string())
    }
}

/// One term in one language.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Term {
    pub lang: String,
    pub text: String,
    /// Must not be used (TBX administrativeStatus forbidden / CSV `forbidden` column).
    pub forbidden: bool,
}

/// Terms that mean the same thing, in any number of languages.
pub type Concept = Vec<Term>;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Termbase {
    pub concepts: Vec<Concept>,
}

/// A source term found in a segment, with the concept's target-language terms.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Hit {
    /// Byte range of the match in the searched text.
    pub span: (usize, usize),
    pub source: String,
    /// The matched term itself is forbidden.
    pub forbidden: bool,
    pub targets: Vec<Term>,
}

fn primary(lang: &str) -> &str {
    lang.split(['-', '_']).next().unwrap_or(lang)
}

fn same_lang(a: &str, b: &str) -> bool {
    primary(a).eq_ignore_ascii_case(primary(b))
}

fn stemmer(lang: &str) -> Option<Stemmer> {
    use Algorithm::*;
    let alg = match primary(lang).to_ascii_lowercase().as_str() {
        "ar" => Arabic,
        "da" => Danish,
        "nl" => Dutch,
        "en" => English,
        "fi" => Finnish,
        "fr" => French,
        "de" => German,
        "el" => Greek,
        "hu" => Hungarian,
        "it" => Italian,
        "no" | "nb" | "nn" => Norwegian,
        "pt" => Portuguese,
        "ro" => Romanian,
        "ru" => Russian,
        "es" => Spanish,
        "sv" => Swedish,
        "ta" => Tamil,
        "tr" => Turkish,
        _ => return None,
    };
    Some(Stemmer::create(alg))
}

/// Lowercased words with byte offsets, and their stems (lowercase when no stemmer).
fn words<'a>(text: &'a str, st: Option<&Stemmer>) -> Vec<(usize, &'a str, String, String)> {
    text.unicode_word_indices()
        .map(|(i, w)| {
            let lower = w.to_lowercase();
            let stem = st.map_or_else(|| lower.clone(), |s| s.stem(&lower).into_owned());
            (i, w, lower, stem)
        })
        .collect()
}

impl Termbase {
    /// A glossary file: `.csv` by extension, else TBX.
    pub fn load(path: &std::path::Path) -> Result<Termbase, Error> {
        let d = path.display();
        let bytes = std::fs::read(path).map_err(|e| Error(format!("{d}: {e}")))?;
        let is_csv = path
            .extension()
            .is_some_and(|e| e.eq_ignore_ascii_case("csv"));
        let tb = if is_csv {
            let text = String::from_utf8(bytes).map_err(|e| Error(format!("{d}: {e}")))?;
            Termbase::from_csv(&text)
        } else {
            Termbase::from_tbx(&bytes)
        };
        tb.map_err(|e| Error(format!("{d}: {}", e.0)))
    }

    /// Every source-language term of `src` found in `text`, with the `tgt` terms of its
    /// concept. Words match by stem ("files" finds "file"), else by exact lowercase form.
    pub fn lookup(&self, text: &str, src: &str, tgt: &str) -> Vec<Hit> {
        let st = stemmer(src);
        let tw = words(text, st.as_ref());
        let mut hits = Vec::new();
        // ponytail: linear scan of all terms per call; index by first stem if termbases get big.
        for concept in &self.concepts {
            let targets: Vec<Term> = concept
                .iter()
                .filter(|t| same_lang(&t.lang, tgt))
                .cloned()
                .collect();
            for term in concept.iter().filter(|t| same_lang(&t.lang, src)) {
                let pw = words(&term.text, st.as_ref());
                if pw.is_empty() || pw.len() > tw.len() {
                    continue;
                }
                for start in 0..=tw.len() - pw.len() {
                    let window = &tw[start..start + pw.len()];
                    let all = window
                        .iter()
                        .zip(&pw)
                        .all(|(a, b)| a.3 == b.3 || a.2 == b.2);
                    if all {
                        let last = &window[pw.len() - 1];
                        hits.push(Hit {
                            span: (window[0].0, last.0 + last.1.len()),
                            source: term.text.clone(),
                            forbidden: term.forbidden,
                            targets: targets.clone(),
                        });
                    }
                }
            }
        }
        hits.sort_by_key(|h| h.span);
        hits
    }

    /// TBX v2 (`termEntry`/`langSet`/`tig`|`ntig`) or v3 (`conceptEntry`/`langSec`/`termSec`).
    pub fn from_tbx(xml: &[u8]) -> Result<Termbase, Error> {
        let mut rd = Reader::from_reader(xml);
        let mut buf = Vec::new();
        let mut out = Termbase::default();
        let mut concept: Option<Concept> = None;
        let mut lang = String::new();
        // The term being read: text and forbidden flag.
        let mut term: Option<(String, bool)> = None;
        // What text is being collected: term text or an administrativeStatus note.
        let mut field: Option<&str> = None;
        let mut text = String::new();
        let attr = |e: &BytesStart, name: &str| -> Option<String> {
            e.attributes()
                .flatten()
                .find(|a| a.key.local_name().as_ref() == name)
                .and_then(|a| {
                    a.normalized_value(quick_xml::XmlVersion::Implicit1_0)
                        .ok()
                        .map(|v| v.into_owned())
                })
        };
        loop {
            buf.clear();
            match rd.read_event_into(&mut buf)? {
                Event::Eof => break,
                Event::Start(e) => match e.local_name().as_ref() {
                    "termEntry" | "conceptEntry" => concept = Some(Vec::new()),
                    "langSet" | "langSec" => lang = attr(&e, "lang").unwrap_or_default(),
                    "tig" | "ntig" | "termSec" => term = Some((String::new(), false)),
                    "term" => {
                        field = Some("term");
                        text.clear();
                    }
                    "termNote" if attr(&e, "type").as_deref() == Some("administrativeStatus") => {
                        field = Some("status");
                        text.clear();
                    }
                    _ => {}
                },
                Event::Text(t) if field.is_some() => text.push_str(&t),
                Event::GeneralRef(g) if field.is_some() => {
                    let r = format!("&{};", &*g);
                    text.push_str(&quick_xml::escape::unescape(&r)?);
                }
                Event::CData(c) if field.is_some() => text.push_str(&c),
                Event::End(e) => match e.local_name().as_ref() {
                    "term" | "termNote" if field.is_some() => {
                        if let Some((t, forbidden)) = term.as_mut() {
                            if field == Some("term") {
                                *t = text.trim().to_string();
                            } else {
                                *forbidden = text.trim().starts_with("forbidden");
                            }
                        }
                        field = None;
                    }
                    "tig" | "ntig" | "termSec" => {
                        if let (Some((t, forbidden)), Some(c)) = (term.take(), concept.as_mut())
                            && !t.is_empty()
                        {
                            c.push(Term {
                                lang: lang.clone(),
                                text: t,
                                forbidden,
                            });
                        }
                    }
                    "termEntry" | "conceptEntry" => {
                        if let Some(c) = concept.take().filter(|c| !c.is_empty()) {
                            out.concepts.push(c);
                        }
                    }
                    _ => {}
                },
                _ => {}
            }
        }
        Ok(out)
    }

    /// CSV with a header row of language codes, e.g. `en,de,forbidden`. Delimiter `,`,
    /// `;` or tab (whichever the header uses most); `"` quoting with `""` escapes. A row
    /// whose `forbidden` column is yes/true/1/x marks its terms after the first column as
    /// forbidden.
    pub fn from_csv(text: &str) -> Result<Termbase, Error> {
        let text = text.strip_prefix('\u{feff}').unwrap_or(text);
        let header = text.lines().next().unwrap_or("");
        let delim = [',', ';', '\t']
            .into_iter()
            .max_by_key(|d| header.matches(*d).count())
            .unwrap_or(',');
        let mut rows = csv_rows(text, delim)?.into_iter();
        let header = rows.next().ok_or(Error("empty CSV".into()))?;
        let header: Vec<String> = header.iter().map(|h| h.trim().to_string()).collect();
        let flag = header
            .iter()
            .position(|h| h.eq_ignore_ascii_case("forbidden"));
        let mut out = Termbase::default();
        for row in rows {
            let forbidden = flag.and_then(|i| row.get(i)).is_some_and(|v| {
                matches!(
                    v.trim().to_ascii_lowercase().as_str(),
                    "yes" | "true" | "1" | "x"
                )
            });
            let mut first = true;
            let concept: Concept = header
                .iter()
                .zip(&row)
                .enumerate()
                .filter(|(i, (_, v))| Some(*i) != flag && !v.trim().is_empty())
                .map(|(_, (lang, v))| {
                    let t = Term {
                        lang: lang.clone(),
                        text: v.trim().to_string(),
                        forbidden: forbidden && !first,
                    };
                    first = false;
                    t
                })
                .collect();
            if !concept.is_empty() {
                out.concepts.push(concept);
            }
        }
        Ok(out)
    }
}

/// RFC 4180 style rows: quoted fields may hold the delimiter, newlines and `""`.
fn csv_rows(text: &str, delim: char) -> Result<Vec<Vec<String>>, Error> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            '"' if quoted => quoted = false,
            '"' if field.is_empty() => quoted = true,
            c if quoted => field.push(c),
            c if c == delim => row.push(std::mem::take(&mut field)),
            '\r' => {}
            '\n' => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
            }
            c => field.push(c),
        }
    }
    if quoted {
        return Err(Error("CSV: unterminated quoted field".into()));
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|r| r.iter().any(|f| !f.trim().is_empty()));
    Ok(rows)
}
