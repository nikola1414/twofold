//! prevod-xliff: XLIFF 1.2 and SDLXLIFF streaming reader and lossless patch writer.
//!
//! The reader records the byte span of every `<target>` (or where one would be
//! inserted). The writer copies the original bytes and replaces only the spans
//! of edited segments (architecture 4.3). Unedited files round-trip byte for byte.

use std::ops::Range;

use prevod_core::{Format, RichText, Run, State, TagKind};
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
    /// SDLXLIFF: target `<mrk mtype="seg">` (elem, start tag, inner) and `<sdl:seg>` start tag.
    Sdl {
        mrk: Option<Mrk>,
        def: Option<Range<usize>>,
    },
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
    /// The byte ranges an edit of this segment may change (empty range = insertion point).
    pub fn target_spans(&self) -> Vec<Range<usize>> {
        match &self.loc {
            TargetLoc::Element { elem, .. } => std::iter::once(elem.clone()).collect(),
            TargetLoc::Missing { at, .. } => std::iter::once(*at..*at).collect(),
            TargetLoc::Sdl { mrk, def } => mrk
                .iter()
                .map(|m| m.elem.clone())
                .chain(def.iter().cloned())
                .collect(),
        }
    }
}

/// (original byte range, replacement bytes)
pub type Patch = (Range<usize>, Vec<u8>);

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
    /// Xliff12, or SdlXliff when the root declares the `sdl` namespace.
    pub format: Format,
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
        let mut format = Format::Xliff12;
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
                let top = stack.last().map(String::as_str);
                let in_unit = top == Some("trans-unit");
                let in_defs = top == Some("seg-defs");
                let is_start = matches!(ev, Event::Start(_));
                match ev {
                    Event::Eof => break,
                    Event::Start(e)
                        if in_unit
                            && matches!(
                                e.local_name().as_ref(),
                                "source" | "target" | "seg-source"
                            ) =>
                    {
                        let inner = r.read_to_end(e.name())?;
                        let inner = inner.start as usize + off..inner.end as usize + off;
                        let end = r.buffer_position() as usize + off;
                        let u = unit.as_mut().ok_or(Error("source outside unit".into()))?;
                        match e.local_name().as_ref() {
                            "source" => {
                                u.source = Some((runs(&bytes[inner.clone()])?, before..end))
                            }
                            "seg-source" => u.seg_source = Some(mrks(&bytes, inner)?),
                            _ => {
                                let rt = runs(&bytes[inner.clone()])?;
                                u.target_mrks = mrks(&bytes, inner.clone())?;
                                let st = state_from(attr(&e, "state").as_deref(), text_of(&rt));
                                u.target = Some(target_seg(
                                    &u.id,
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
                    }
                    Event::Empty(e) if in_unit && e.local_name().as_ref() == "target" => {
                        let u = unit.as_mut().ok_or(Error("target outside unit".into()))?;
                        let st = state_from(attr(&e, "state").as_deref(), false);
                        u.target = Some(target_seg(
                            &u.id,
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
                    Event::Start(e) | Event::Empty(e)
                        if in_defs && e.local_name().as_ref() == "seg" =>
                    {
                        let u = unit.as_mut().ok_or(Error("seg-defs outside unit".into()))?;
                        u.defs.push(SegDef {
                            id: attr(&e, "id").unwrap_or_default(),
                            start_tag: before..after,
                            conf: attr(&e, "conf"),
                            locked: attr(&e, "locked").as_deref() == Some("true"),
                        });
                        if is_start {
                            r.read_to_end(e.name())?;
                        }
                    }
                    Event::Start(e) => {
                        let name = e.local_name().as_ref().to_string();
                        if name == "xliff"
                            && e.attributes()
                                .flatten()
                                .any(|a| a.key.as_ref() == "xmlns:sdl")
                        {
                            format = Format::SdlXliff;
                        }
                        if name == "file" && src_lang.is_none() {
                            src_lang = attr(&e, "source-language");
                            tgt_lang = attr(&e, "target-language");
                        }
                        if name == "trans-unit" {
                            unit = Some(Unit {
                                id: attr(&e, "id").unwrap_or_default(),
                                locked: attr(&e, "translate").as_deref() == Some("no")
                                    || attr(&e, "locked").as_deref() == Some("true"),
                                ..Unit::default()
                            });
                        }
                        stack.push(name);
                    }
                    Event::End(e) => {
                        stack.pop();
                        if e.local_name().as_ref() == "trans-unit" {
                            let u = unit.take().ok_or(Error("unbalanced trans-unit".into()))?;
                            if u.seg_source.is_some() {
                                segments.extend(u.into_sdl_segments(&bytes)?);
                            } else {
                                segments.push(u.into_segment(&bytes)?);
                            }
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
            format,
        })
    }

    pub fn original(&self) -> &[u8] {
        &self.bytes
    }

    /// Rebuild the file: original bytes with only edited targets replaced.
    pub fn save(&self, edits: &[Edit]) -> Result<Vec<u8>, Error> {
        let mut patches = self.patches(edits)?;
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

    /// The byte replacements `save` applies: (original span, new bytes).
    pub fn patches(&self, edits: &[Edit]) -> Result<Vec<Patch>, Error> {
        let mut patches = Vec::new();
        for ed in edits {
            let seg = self
                .segments
                .iter()
                .find(|s| s.id == ed.id)
                .ok_or(Error(format!("no segment {}", ed.id)))?;
            if seg.locked {
                return Err(Error(format!("segment {} is locked", ed.id)));
            }
            let body = serialize(&ed.target);
            match &seg.loc {
                TargetLoc::Element {
                    elem,
                    start_tag,
                    inner,
                    name,
                } => {
                    let tag = set_attr(
                        &self.bytes[start_tag.clone()],
                        "state",
                        Some(state_value(ed.state)),
                    );
                    let new = self.fill(elem, &tag, inner, &body, name);
                    patches.push((elem.clone(), new));
                }
                TargetLoc::Missing { at, indent } => patches.push((
                    *at..*at,
                    [
                        indent,
                        &b"<target state=\""[..],
                        state_value(ed.state).as_bytes(),
                        b"\">",
                        &body,
                        b"</target>",
                    ]
                    .concat(),
                )),
                TargetLoc::Sdl { mrk, def } => {
                    // ponytail: needs an existing target <mrk> and <sdl:seg>; Trados always writes both.
                    let Mrk {
                        elem,
                        start_tag,
                        inner,
                        ..
                    } = mrk
                        .as_ref()
                        .ok_or(Error(format!("segment {} has no target mrk", seg.id)))?;
                    let def = def
                        .as_ref()
                        .ok_or(Error(format!("segment {} has no sdl:seg", seg.id)))?;
                    let tag = self.bytes[start_tag.clone()].to_vec();
                    patches.push((elem.clone(), self.fill(elem, &tag, inner, &body, b"mrk")));
                    let d = set_attr(&self.bytes[def.clone()], "conf", conf_value(ed.state));
                    patches.push((def.clone(), d));
                }
            }
        }
        Ok(patches)
    }

    /// An element with a new start tag and body, keeping the original end tag.
    fn fill(
        &self,
        elem: &Range<usize>,
        tag: &[u8],
        inner: &Option<Range<usize>>,
        body: &[u8],
        name: &[u8],
    ) -> Vec<u8> {
        match inner {
            Some(i) => [tag, body, &self.bytes[i.end..elem.end]].concat(),
            None => {
                let open = tag.trim_ascii_end().strip_suffix(b"/>").unwrap_or(tag);
                [open.trim_ascii_end(), b">", body, b"</", name, b">"].concat()
            }
        }
    }
}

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

/// Set, add or (with None) remove one attribute in a start tag, leaving all other bytes alone.
// ponytail: byte scan for ` name=`; a full attribute tokenizer if another attr value ever contains it.
fn set_attr(tag: &[u8], name: &str, value: Option<&str>) -> Vec<u8> {
    let key = format!("{name}=");
    let key = key.as_bytes();
    let found = tag
        .windows(key.len() + 1)
        .position(|w| w[1..] == *key && w[0].is_ascii_whitespace());
    if let Some(p) = found {
        let q = p + 1 + key.len();
        if let Some(&quote) = tag.get(q).filter(|&&c| c == b'"' || c == b'\'')
            && let Some(len) = tag[q + 1..].iter().position(|&c| c == quote)
        {
            let end = q + 1 + len;
            return match value {
                Some(v) => [&tag[..q + 1], v.as_bytes(), &tag[end..]].concat(),
                None => [&tag[..p], &tag[end + 1..]].concat(),
            };
        }
    }
    let Some(v) = value else {
        return tag.to_vec();
    };
    let name_end = tag
        .iter()
        .position(|c| c.is_ascii_whitespace() || *c == b'>' || *c == b'/')
        .unwrap_or(tag.len());
    [
        &tag[..name_end],
        b" ",
        name.as_bytes(),
        b"=\"",
        v.as_bytes(),
        b"\"",
        &tag[name_end..],
    ]
    .concat()
}

/// A `<mrk mtype="seg">` inside `<seg-source>` or `<target>`.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Mrk {
    mid: String,
    elem: Range<usize>,
    start_tag: Range<usize>,
    /// None for a self-closing `<mrk .../>`.
    inner: Option<Range<usize>>,
}

/// An SDLXLIFF `<sdl:seg>` in `<sdl:seg-defs>`.
#[derive(Debug, Clone)]
struct SegDef {
    id: String,
    start_tag: Range<usize>,
    conf: Option<String>,
    locked: bool,
}

/// Find every segment marker in `span`, at any depth (they may sit inside `<g>`).
fn mrks(bytes: &[u8], span: Range<usize>) -> Result<Vec<Mrk>, Error> {
    let mut r = Reader::from_reader(&bytes[span.clone()]);
    let off = span.start;
    let mut out = Vec::new();
    loop {
        let before = r.buffer_position() as usize + off;
        let ev = r.read_event()?;
        let after = r.buffer_position() as usize + off;
        match ev {
            Event::Eof => break,
            Event::Start(e)
                if e.local_name().as_ref() == "mrk"
                    && attr(&e, "mtype").as_deref() == Some("seg") =>
            {
                let inner = r.read_to_end(e.name())?;
                out.push(Mrk {
                    mid: attr(&e, "mid").unwrap_or_default(),
                    elem: before..r.buffer_position() as usize + off,
                    start_tag: before..after,
                    inner: Some(inner.start as usize + off..inner.end as usize + off),
                });
            }
            Event::Empty(e)
                if e.local_name().as_ref() == "mrk"
                    && attr(&e, "mtype").as_deref() == Some("seg") =>
            {
                out.push(Mrk {
                    mid: attr(&e, "mid").unwrap_or_default(),
                    elem: before..after,
                    start_tag: before..after,
                    inner: None,
                });
            }
            _ => {}
        }
    }
    Ok(out)
}

/// SDLXLIFF confirmation levels (`sdl:seg conf`) to core states.
fn conf_state(conf: Option<&str>) -> State {
    match conf {
        Some("Draft") => State::Draft,
        Some("Translated") => State::Translated,
        Some("ApprovedTranslation" | "ApprovedSignOff") => State::Confirmed,
        Some("RejectedTranslation" | "RejectedSignOff") => State::Rejected,
        _ => State::New,
    }
}

/// None removes the attribute (Trados writes no `conf` for untranslated).
fn conf_value(s: State) -> Option<&'static str> {
    match s {
        State::New => None,
        State::Draft => Some("Draft"),
        State::Translated => Some("Translated"),
        State::Confirmed => Some("ApprovedTranslation"),
        State::Rejected => Some("RejectedTranslation"),
    }
}

#[derive(Default)]
struct Unit {
    id: String,
    locked: bool,
    /// Source runs and the `<source>` element span.
    source: Option<(RichText, Range<usize>)>,
    target: Option<Segment>,
    seg_source: Option<Vec<Mrk>>,
    target_mrks: Vec<Mrk>,
    defs: Vec<SegDef>,
}

impl Unit {
    /// Plain XLIFF 1.2: the unit is one segment.
    fn into_segment(self, bytes: &[u8]) -> Result<Segment, Error> {
        let id = self.id;
        let (source, src_elem) = self
            .source
            .ok_or(Error(format!("unit {id} has no source")))?;
        let mut seg = self.target.unwrap_or_else(|| {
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
        seg.locked = self.locked;
        Ok(seg)
    }

    /// SDLXLIFF: one segment per `<mrk mtype="seg">` in `<seg-source>`, id = mid.
    fn into_sdl_segments(self, bytes: &[u8]) -> Result<Vec<Segment>, Error> {
        let mut out = Vec::new();
        for m in self.seg_source.unwrap_or_default() {
            let tm = self.target_mrks.iter().find(|t| t.mid == m.mid).cloned();
            let def = self.defs.iter().find(|d| d.id == m.mid);
            let target = match &tm {
                Some(Mrk { inner: Some(i), .. }) => Some(runs(&bytes[i.clone()])?),
                Some(_) => Some(vec![]),
                None => None,
            };
            out.push(Segment {
                id: m.mid.clone(),
                source: match &m.inner {
                    Some(i) => runs(&bytes[i.clone()])?,
                    None => vec![],
                },
                target,
                state: conf_state(def.and_then(|d| d.conf.as_deref())),
                locked: self.locked || def.is_some_and(|d| d.locked),
                loc: TargetLoc::Sdl {
                    mrk: tm,
                    def: def.map(|d| d.start_tag.clone()),
                },
            });
        }
        Ok(out)
    }
}
