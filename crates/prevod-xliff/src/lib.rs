//! prevod-xliff: XLIFF 1.2 streaming reader and lossless patch writer.
//!
//! The reader records the byte span of every `<target>` (or where one would be
//! inserted). The writer copies the original bytes and replaces only the spans
//! of edited segments (architecture 4.3). Unedited files round-trip byte for byte.

use std::ops::Range;

use prevod_core::{RichText, Run, State, TagKind};
use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

#[derive(Debug)]
pub struct Error(pub String);

impl<E: std::fmt::Display> From<E> for Error {
    fn from(e: E) -> Self {
        Error(e.to_string())
    }
}

/// Where a segment's target lives in the original bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
enum TargetLoc {
    /// `<target ...>inner</target>`, or `<target .../>` when `inner` is None.
    Element {
        elem: Range<usize>,
        start_tag: Range<usize>,
        inner: Option<Range<usize>>,
        name: Vec<u8>,
    },
    /// No `<target>`: insert after `</source>` with the source's indentation.
    Missing { at: usize, indent: Vec<u8> },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Segment {
    pub id: String,
    pub source: RichText,
    pub target: Option<RichText>,
    pub state: State,
    pub locked: bool,
    loc: TargetLoc,
}

impl Segment {
    /// The bytes an edit of this segment may change (empty range = insertion point).
    pub fn target_span(&self) -> Range<usize> {
        match &self.loc {
            TargetLoc::Element { elem, .. } => elem.clone(),
            TargetLoc::Missing { at, .. } => *at..*at,
        }
    }
}

pub struct Edit {
    pub id: String,
    pub target: RichText,
    pub state: State,
}

pub struct Xliff12 {
    bytes: Vec<u8>,
    pub segments: Vec<Segment>,
    /// Languages of the first `<file>` element.
    pub src_lang: Option<String>,
    pub tgt_lang: Option<String>,
}

fn attr(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.local_name().as_ref() == name)
        .map(|a| a.value.into_owned())
}

fn state_from(attr: Option<&str>, has_text: bool) -> State {
    match attr {
        Some("new" | "needs-translation") => State::New,
        Some("translated") => State::Translated,
        Some("signed-off" | "final") => State::Confirmed,
        Some(s) if s.starts_with("needs-") => State::Draft,
        _ if has_text => State::Translated,
        _ => State::New,
    }
}

fn state_value(s: State) -> &'static str {
    match s {
        State::New => "new",
        State::Draft => "needs-review-translation",
        State::Translated => "translated",
        State::Confirmed => "final",
        State::Rejected => "needs-translation",
    }
}

/// Parse inline content into runs. Tags keep their exact original bytes.
fn runs(inner: &[u8]) -> Result<RichText, Error> {
    let mut r = Reader::from_reader(inner);
    let mut out = Vec::new();
    let mut text: Option<Range<usize>> = None;
    let flush = |text: &mut Option<Range<usize>>, out: &mut RichText| -> Result<(), Error> {
        if let Some(t) = text.take() {
            let raw = std::str::from_utf8(&inner[t])?;
            out.push(Run::Text(quick_xml::escape::unescape(raw)?.into_owned()));
        }
        Ok(())
    };
    loop {
        let before = r.buffer_position() as usize;
        let ev = r.read_event()?;
        let after = r.buffer_position() as usize;
        let tag = |kind, id: Option<String>, end: usize, out: &mut RichText| {
            out.push(Run::Tag {
                id: id.unwrap_or_default(),
                kind,
                original_xml: inner[before..end].to_vec(),
            })
        };
        match ev {
            Event::Eof => break,
            Event::Text(_) | Event::GeneralRef(_) => {
                text = Some(text.map_or(before..after, |t| t.start..after));
            }
            Event::CData(c) => {
                flush(&mut text, &mut out)?;
                out.push(Run::Text(c.into_inner().into_owned()));
            }
            Event::Empty(e) => {
                flush(&mut text, &mut out)?;
                tag(TagKind::Standalone, attr(&e, "id"), after, &mut out);
            }
            Event::Start(e) => {
                flush(&mut text, &mut out)?;
                let name = e.local_name().as_ref().to_string();
                if matches!(name.as_str(), "g" | "mrk") {
                    tag(TagKind::Open, attr(&e, "id"), after, &mut out);
                } else {
                    // bpt/ept/ph/it/sub carry native code: one opaque tag.
                    r.read_to_end(e.name())?;
                    let end = r.buffer_position() as usize;
                    let kind = match name.as_str() {
                        "bpt" => TagKind::Open,
                        "ept" => TagKind::Close,
                        _ => TagKind::Standalone,
                    };
                    tag(kind, attr(&e, "id"), end, &mut out);
                }
            }
            Event::End(_) => {
                flush(&mut text, &mut out)?;
                tag(TagKind::Close, None, after, &mut out);
            }
            _ => {
                flush(&mut text, &mut out)?;
                tag(TagKind::Standalone, None, after, &mut out);
            }
        }
    }
    flush(&mut text, &mut out)?;
    Ok(out)
}

fn text_of(rt: &RichText) -> bool {
    rt.iter()
        .any(|r| matches!(r, Run::Text(t) if !t.trim().is_empty()) || matches!(r, Run::Tag { .. }))
}

impl Xliff12 {
    pub fn parse(bytes: Vec<u8>) -> Result<Self, Error> {
        let mut segments = Vec::new();
        let (mut src_lang, mut tgt_lang) = (None, None);
        {
            // quick-xml skips a BOM and counts positions after it; count from the BOM ourselves.
            let off = if bytes.starts_with(b"\xEF\xBB\xBF") {
                3
            } else {
                0
            };
            let mut r = Reader::from_reader(&bytes[off..]);
            let mut stack: Vec<String> = Vec::new();
            let mut unit: Option<Unit> = None;
            loop {
                let before = r.buffer_position() as usize + off;
                let ev = r.read_event()?;
                let after = r.buffer_position() as usize + off;
                let in_unit = stack.last().is_some_and(|n| n == "trans-unit");
                match ev {
                    Event::Eof => break,
                    Event::Start(e)
                        if in_unit && matches!(e.local_name().as_ref(), "source" | "target") =>
                    {
                        let inner = r.read_to_end(e.name())?;
                        let inner = inner.start as usize + off..inner.end as usize + off;
                        let end = r.buffer_position() as usize + off;
                        let u = unit.as_mut().ok_or(Error("source outside unit".into()))?;
                        let rt = runs(&bytes[inner.clone()])?;
                        if e.local_name().as_ref() == "source" {
                            u.2 = Some((rt, before..end));
                        } else {
                            let st = state_from(attr(&e, "state").as_deref(), text_of(&rt));
                            u.3 = Some(target_seg(
                                &u.0,
                                st,
                                Some(rt),
                                TargetLoc::Element {
                                    elem: before..end,
                                    start_tag: before..after,
                                    inner: Some(inner),
                                    name: e.name().as_ref().as_bytes().to_vec(),
                                },
                            ));
                        }
                    }
                    Event::Empty(e) if in_unit && e.local_name().as_ref() == "target" => {
                        let u = unit.as_mut().ok_or(Error("target outside unit".into()))?;
                        let st = state_from(attr(&e, "state").as_deref(), false);
                        u.3 = Some(target_seg(
                            &u.0,
                            st,
                            Some(vec![]),
                            TargetLoc::Element {
                                elem: before..after,
                                start_tag: before..after,
                                inner: None,
                                name: e.name().as_ref().as_bytes().to_vec(),
                            },
                        ));
                    }
                    Event::Start(e) => {
                        if e.local_name().as_ref() == "file" && src_lang.is_none() {
                            src_lang = attr(&e, "source-language");
                            tgt_lang = attr(&e, "target-language");
                        }
                        if e.local_name().as_ref() == "trans-unit" {
                            let locked = attr(&e, "translate").as_deref() == Some("no")
                                || attr(&e, "locked").as_deref() == Some("true");
                            unit = Some((attr(&e, "id").unwrap_or_default(), locked, None, None));
                        }
                        stack.push(e.local_name().as_ref().to_string());
                    }
                    Event::End(e) => {
                        stack.pop();
                        if e.local_name().as_ref() == "trans-unit" {
                            let (id, locked, source, target) =
                                unit.take().ok_or(Error("unbalanced trans-unit".into()))?;
                            let (source, src_elem) =
                                source.ok_or(Error(format!("unit {id} has no source")))?;
                            let mut seg = target.unwrap_or_else(|| {
                                let line = bytes[..src_elem.start]
                                    .iter()
                                    .rposition(|&b| b == b'\n')
                                    .map_or(0, |p| p + 1);
                                let indent = bytes[line..src_elem.start].to_vec();
                                let nl: &[u8] = if line >= 2 && bytes[line - 2] == b'\r' {
                                    b"\r\n"
                                } else {
                                    b"\n"
                                };
                                let indent = if indent.iter().all(|b| b.is_ascii_whitespace()) {
                                    [nl, &indent].concat()
                                } else {
                                    vec![]
                                };
                                target_seg(
                                    &id,
                                    State::New,
                                    None,
                                    TargetLoc::Missing {
                                        at: src_elem.end,
                                        indent,
                                    },
                                )
                            });
                            seg.source = source;
                            seg.locked = locked;
                            segments.push(seg);
                        }
                    }
                    _ => {}
                }
            }
        }
        Ok(Xliff12 {
            bytes,
            segments,
            src_lang,
            tgt_lang,
        })
    }

    pub fn original(&self) -> &[u8] {
        &self.bytes
    }

    /// Rebuild the file: original bytes with only edited targets replaced.
    pub fn save(&self, edits: &[Edit]) -> Result<Vec<u8>, Error> {
        let mut patches: Vec<(Range<usize>, Vec<u8>)> = Vec::new();
        for ed in edits {
            let seg = self
                .segments
                .iter()
                .find(|s| s.id == ed.id)
                .ok_or(Error(format!("no segment {}", ed.id)))?;
            let body = serialize(&ed.target);
            let state = state_value(ed.state).as_bytes();
            patches.push(match &seg.loc {
                TargetLoc::Element {
                    elem,
                    start_tag,
                    inner,
                    name,
                } => {
                    let tag = set_state(&self.bytes[start_tag.clone()], state);
                    let mut out = match inner {
                        Some(i) => {
                            // Keep the original start tag (with patched state); swap the content.
                            let mut v = tag;
                            v.extend_from_slice(&body);
                            v.extend_from_slice(&self.bytes[i.end..elem.end]);
                            v
                        }
                        None => {
                            let open = tag.trim_ascii_end().strip_suffix(b"/>").unwrap_or(&tag);
                            [open.trim_ascii_end(), b">", &body, b"</", name, b">"].concat()
                        }
                    };
                    out.shrink_to_fit();
                    (elem.clone(), out)
                }
                TargetLoc::Missing { at, indent } => (
                    *at..*at,
                    [
                        indent,
                        &b"<target state=\""[..],
                        state,
                        b"\">",
                        &body,
                        b"</target>",
                    ]
                    .concat(),
                ),
            });
        }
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
        Ok(out)
    }
}

/// (id, locked, source with its element span, target)
type Unit = (
    String,
    bool,
    Option<(RichText, Range<usize>)>,
    Option<Segment>,
);

fn target_seg(id: &str, state: State, target: Option<RichText>, loc: TargetLoc) -> Segment {
    Segment {
        id: id.to_string(),
        source: vec![],
        target,
        state,
        locked: false,
        loc,
    }
}

fn serialize(rt: &RichText) -> Vec<u8> {
    let mut out = Vec::new();
    for run in rt {
        match run {
            Run::Text(t) => out.extend_from_slice(
                t.replace('&', "&amp;")
                    .replace('<', "&lt;")
                    .replace('>', "&gt;")
                    .as_bytes(),
            ),
            Run::Tag { original_xml, .. } => out.extend_from_slice(original_xml),
        }
    }
    out
}

/// Set (or add) the `state` attribute in a start tag, leaving all other bytes alone.
// ponytail: byte scan for ` state=`; a full attribute tokenizer if another attr value ever contains it.
fn set_state(tag: &[u8], value: &[u8]) -> Vec<u8> {
    let found = tag
        .windows(7)
        .position(|w| w[1..] == *b"state=" && w[0].is_ascii_whitespace());
    if let Some(p) = found {
        let q = p + 7;
        if let Some(&quote) = tag.get(q).filter(|&&c| c == b'"' || c == b'\'')
            && let Some(len) = tag[q + 1..].iter().position(|&c| c == quote)
        {
            return [&tag[..q + 1], value, &tag[q + 1 + len..]].concat();
        }
    }
    let name_end = tag
        .iter()
        .position(|c| c.is_ascii_whitespace() || *c == b'>' || *c == b'/')
        .unwrap_or(tag.len());
    [
        &tag[..name_end],
        b" state=\"",
        value,
        b"\"",
        &tag[name_end..],
    ]
    .concat()
}
