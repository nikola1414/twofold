//! Translation memory (architecture 4.4): TMX 1.4b import and export, SQLite storage.

use std::io::{self, BufRead, Read, Write};
use std::path::Path;

use prevod_core::{RichText, Run};
use quick_xml::Reader;
use quick_xml::escape::escape;
use quick_xml::events::{BytesStart, Event};
use rusqlite::{Connection, params};

#[derive(Debug)]
pub struct Error(pub String);

impl<E: std::fmt::Display> From<E> for Error {
    fn from(e: E) -> Self {
        Error(e.to_string())
    }
}

/// One source/target pair.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Entry {
    pub src_lang: String,
    pub tgt_lang: String,
    /// Inner XML of the TMX `<seg>`, kept exactly as written.
    pub source: String,
    pub target: String,
    pub client: Option<String>,
    pub domain: Option<String>,
    /// TMX date (`YYYYMMDDThhmmssZ`): `changedate`, else `creationdate`.
    pub date: Option<String>,
}

impl Entry {
    pub fn source_runs(&self) -> Result<RichText, Error> {
        seg_runs(&self.source)
    }
    pub fn target_runs(&self) -> Result<RichText, Error> {
        seg_runs(&self.target)
    }
}

/// TMX inline tags (bpt/ept/ph/it/ut) become opaque `Run::Tag`s.
fn seg_runs(xml: &str) -> Result<RichText, Error> {
    prevod_xliff::runs(xml.as_bytes()).map_err(|e| Error(e.0))
}

/// Lowercased text, numbers as `#`, tags as U+FFFC, whitespace collapsed.
pub fn normalize(rt: &RichText) -> String {
    let mut out = String::new();
    for run in rt {
        match run {
            Run::Tag { .. } => out.push('\u{FFFC}'),
            Run::Text(t) => {
                let mut chars = t.chars().peekable();
                while let Some(c) = chars.next() {
                    if c.is_ascii_digit() {
                        // 1,000.50 is one number.
                        while chars
                            .peek()
                            .is_some_and(|n| n.is_ascii_digit() || *n == ',' || *n == '.')
                        {
                            chars.next();
                        }
                        out.push('#');
                    } else {
                        out.extend(c.to_lowercase());
                    }
                }
            }
        }
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS tu (
    id INTEGER PRIMARY KEY,
    src_lang TEXT NOT NULL,
    tgt_lang TEXT NOT NULL,
    source TEXT NOT NULL,
    target TEXT NOT NULL,
    norm TEXT NOT NULL,
    client TEXT,
    domain TEXT,
    date TEXT
);
CREATE INDEX IF NOT EXISTS tu_langs ON tu (src_lang, tgt_lang);";

/// What one TMX import did. Skipped units are counted, never dropped silently.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Import {
    /// Entries stored (one per source/target pair).
    pub added: usize,
    /// `<tu>`s with no tuv in the source language (not even the same primary subtag).
    pub skipped_no_source: usize,
    /// `<tu>`s with a source but no target tuv.
    pub skipped_no_target: usize,
}

pub struct Tm {
    conn: Connection,
}

impl Tm {
    pub fn open(path: &Path) -> Result<Tm, Error> {
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Tm, Error> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(conn: Connection) -> Result<Tm, Error> {
        conn.execute_batch(SCHEMA)?;
        Ok(Tm { conn })
    }

    pub fn len(&self) -> Result<usize, Error> {
        let n: i64 = self
            .conn
            .query_row("SELECT count(*) FROM tu", [], |r| r.get(0))?;
        Ok(n as usize)
    }

    pub fn is_empty(&self) -> Result<bool, Error> {
        Ok(self.len()? == 0)
    }

    /// Every entry in import order.
    pub fn entries(&self) -> Result<Vec<Entry>, Error> {
        let mut out = Vec::new();
        self.each(|e| {
            out.push(e);
            Ok(())
        })?;
        Ok(out)
    }

    /// Normalized source of every entry in import order.
    pub fn norms(&self) -> Result<Vec<String>, Error> {
        let mut st = self.conn.prepare("SELECT norm FROM tu ORDER BY id")?;
        let rows = st.query_map([], |r| r.get(0))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    fn each(&self, mut f: impl FnMut(Entry) -> Result<(), Error>) -> Result<(), Error> {
        let mut st = self.conn.prepare(
            "SELECT src_lang, tgt_lang, source, target, client, domain, date FROM tu ORDER BY id",
        )?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            f(Entry {
                src_lang: r.get(0)?,
                tgt_lang: r.get(1)?,
                source: r.get(2)?,
                target: r.get(3)?,
                client: r.get(4)?,
                domain: r.get(5)?,
                date: r.get(6)?,
            })?;
        }
        Ok(())
    }

    /// Streams a TMX file into the memory. All or nothing: on error nothing is stored.
    /// Returns what was added and what was skipped.
    pub fn import_tmx<R: BufRead>(&mut self, r: R) -> Result<Import, Error> {
        let tx = self.conn.transaction()?;
        let n = {
            let mut ins = tx.prepare(
                "INSERT INTO tu (src_lang, tgt_lang, source, target, norm, client, domain, date)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
            )?;
            read_tmx(r, |e| {
                let norm = normalize(&e.source_runs()?);
                ins.execute(params![
                    e.src_lang, e.tgt_lang, e.source, e.target, norm, e.client, e.domain, e.date
                ])?;
                Ok(())
            })?
        };
        tx.commit()?;
        Ok(n)
    }

    /// Writes the whole memory as TMX 1.4b, one `<tu>` per entry.
    pub fn export_tmx<W: Write>(&self, mut w: W) -> Result<(), Error> {
        let langs: Vec<String> = self
            .conn
            .prepare("SELECT DISTINCT src_lang FROM tu")?
            .query_map([], |r| r.get(0))?
            .collect::<Result<_, _>>()?;
        let srclang = match langs.as_slice() {
            [one] => one.as_str(),
            _ => "*all*",
        };
        write!(
            w,
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tmx version=\"1.4\">\n \
             <header creationtool=\"Prevod\" creationtoolversion=\"{}\" segtype=\"sentence\" \
             o-tmf=\"prevod\" adminlang=\"en-US\" srclang=\"{}\" datatype=\"plaintext\"/>\n <body>\n",
            env!("CARGO_PKG_VERSION"),
            escape(srclang)
        )?;
        self.each(|e| {
            match &e.date {
                Some(d) => writeln!(w, "  <tu creationdate=\"{}\">", escape(d.as_str()))?,
                None => w.write_all(b"  <tu>\n")?,
            }
            for (kind, v) in [("x-client", &e.client), ("x-domain", &e.domain)] {
                if let Some(v) = v {
                    writeln!(w, "   <prop type=\"{kind}\">{}</prop>", escape(v.as_str()))?;
                }
            }
            for (lang, seg) in [(&e.src_lang, &e.source), (&e.tgt_lang, &e.target)] {
                writeln!(
                    w,
                    "   <tuv xml:lang=\"{}\"><seg>{seg}</seg></tuv>",
                    escape(lang.as_str())
                )?;
            }
            w.write_all(b"  </tu>\n")?;
            Ok(())
        })?;
        w.write_all(b" </body>\n</tmx>\n")?;
        Ok(())
    }
}

fn attr(e: &BytesStart, name: &str) -> Option<String> {
    e.attributes()
        .flatten()
        .find(|a| a.key.local_name().as_ref() == name)
        .map(|a| a.value.into_owned())
}

#[derive(Default)]
struct Tu {
    date: Option<String>,
    client: Option<String>,
    domain: Option<String>,
    tuvs: Vec<(String, String)>,
}

/// Decodes a UTF-16 stream to UTF-8 chunk by chunk, so a large file is never held twice.
struct Utf16<R> {
    inner: R,
    big_endian: bool,
    /// Raw bytes not decoded yet: an odd byte or a high surrogate split across chunks.
    rest: Vec<u8>,
    out: Vec<u8>,
    pos: usize,
}

impl<R: Read> Read for Utf16<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        while self.pos == self.out.len() {
            self.out.clear();
            self.pos = 0;
            let mut chunk = [0u8; 16 * 1024];
            let n = self.inner.read(&mut chunk)?;
            if n == 0 {
                if self.rest.is_empty() {
                    return Ok(0);
                }
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "truncated UTF-16",
                ));
            }
            self.rest.extend_from_slice(&chunk[..n]);
            let mut units: Vec<u16> = self
                .rest
                .as_chunks::<2>()
                .0
                .iter()
                .map(|&b| {
                    if self.big_endian {
                        u16::from_be_bytes(b)
                    } else {
                        u16::from_le_bytes(b)
                    }
                })
                .collect();
            let mut keep = self.rest.len() % 2;
            if units.last().is_some_and(|u| (0xD800..0xDC00).contains(u)) {
                units.pop();
                keep += 2;
            }
            self.rest.drain(..self.rest.len() - keep);
            for c in char::decode_utf16(units) {
                let c = c.map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?;
                self.out
                    .extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
            }
        }
        let n = buf.len().min(self.out.len() - self.pos);
        buf[..n].copy_from_slice(&self.out[self.pos..self.pos + n]);
        self.pos += n;
        Ok(n)
    }
}

/// Streaming TMX reader: calls `sink` for each source/target pair, returns the counts.
/// UTF-16 (LE or BE) is detected by its BOM, or without one by the `<?` of the declaration.
fn read_tmx<R: BufRead>(
    mut r: R,
    sink: impl FnMut(Entry) -> Result<(), Error>,
) -> Result<Import, Error> {
    // Read the first 4 bytes for real: fill_buf may return fewer.
    let mut head = Vec::with_capacity(4);
    (&mut r).take(4).read_to_end(&mut head)?;
    let utf16 = match head.as_slice() {
        [0xFF, 0xFE, ..] => Some((false, 2)),
        [0xFE, 0xFF, ..] => Some((true, 2)),
        [b'<', 0, b'?', 0, ..] => Some((false, 0)),
        [0, b'<', 0, b'?', ..] => Some((true, 0)),
        _ => None,
    };
    match utf16 {
        Some((big_endian, bom)) => {
            let dec = Utf16 {
                inner: io::Cursor::new(head.split_off(bom)).chain(r),
                big_endian,
                rest: Vec::new(),
                out: Vec::new(),
                pos: 0,
            };
            parse_tmx(io::BufReader::new(dec), sink)
        }
        None => parse_tmx(io::Cursor::new(head).chain(r), sink),
    }
}

fn parse_tmx<R: BufRead>(
    r: R,
    mut sink: impl FnMut(Entry) -> Result<(), Error>,
) -> Result<Import, Error> {
    let mut rd = Reader::from_reader(r);
    let mut buf = Vec::new();
    let mut report = Import::default();
    let mut depth = 0usize;
    let mut saw_root = false;
    let mut srclang: Option<String> = None;
    let mut tu: Option<Tu> = None;
    let mut lang = String::new();
    let mut prop: Option<(String, String)> = None;
    // Inside <seg>: raw inner XML so far, and nesting depth below <seg>.
    let mut seg: Option<(String, usize)> = None;

    loop {
        buf.clear();
        let ev = rd.read_event_into(&mut buf)?;
        if let Some((s, d)) = seg.as_mut() {
            match &ev {
                Event::Start(e) => {
                    *d += 1;
                    s.push('<');
                    s.push_str(e);
                    s.push('>');
                }
                Event::Empty(e) => {
                    s.push('<');
                    s.push_str(e);
                    s.push_str("/>");
                }
                Event::End(e) if *d > 0 => {
                    *d -= 1;
                    s.push_str("</");
                    s.push_str(e);
                    s.push('>');
                }
                Event::End(_) => {
                    let (s, _) = seg.take().unwrap_or_default();
                    if let Some(t) = tu.as_mut() {
                        t.tuvs.push((lang.clone(), s));
                    }
                    depth -= 1;
                }
                Event::Text(t) => s.push_str(t),
                Event::GeneralRef(g) => {
                    s.push('&');
                    s.push_str(g);
                    s.push(';');
                }
                Event::CData(c) => {
                    s.push_str("<![CDATA[");
                    s.push_str(c);
                    s.push_str("]]>");
                }
                Event::Eof => return Err(Error("unexpected end of file inside <seg>".into())),
                _ => {}
            }
            continue;
        }
        match ev {
            Event::Eof if depth == 0 => break,
            Event::Eof => return Err(Error("unexpected end of file".into())),
            Event::Start(ref e) | Event::Empty(ref e) => {
                let empty = matches!(ev, Event::Empty(_));
                let name = e.local_name().as_ref().to_string();
                if depth == 0 {
                    if name != "tmx" || saw_root {
                        return Err(Error("not a TMX file (no <tmx> root)".into()));
                    }
                    saw_root = true;
                }
                match name.as_str() {
                    "header" => srclang = attr(e, "srclang").filter(|l| l != "*all*"),
                    "tu" => {
                        tu = Some(Tu {
                            date: attr(e, "changedate").or_else(|| attr(e, "creationdate")),
                            ..Tu::default()
                        })
                    }
                    "tuv" => lang = attr(e, "lang").unwrap_or_default(),
                    "prop" if !empty => {
                        prop = Some((attr(e, "type").unwrap_or_default(), String::new()))
                    }
                    "seg" if empty => {
                        if let Some(t) = tu.as_mut() {
                            t.tuvs.push((lang.clone(), String::new()));
                        }
                    }
                    "seg" => seg = Some((String::new(), 0)),
                    _ => {}
                }
                if !empty {
                    depth += 1;
                }
            }
            Event::Text(ref t) => {
                if let Some((_, v)) = prop.as_mut() {
                    v.push_str(t);
                }
            }
            Event::GeneralRef(ref g) => {
                if let Some((_, v)) = prop.as_mut() {
                    v.push('&');
                    v.push_str(g);
                    v.push(';');
                }
            }
            Event::End(ref e) => {
                depth -= 1;
                match e.local_name().as_ref() {
                    "prop" => {
                        if let (Some((kind, raw)), Some(t)) = (prop.take(), tu.as_mut()) {
                            let v = quick_xml::escape::unescape(&raw)?.into_owned();
                            match kind.as_str() {
                                "x-client" | "client" => t.client = Some(v),
                                "x-domain" | "domain" => t.domain = Some(v),
                                _ => {}
                            }
                        }
                    }
                    "tu" => {
                        let Some(t) = tu.take() else { continue };
                        // Source: the tuv in the header's srclang, else one with the same
                        // primary subtag (en-GB for en-US), else (srclang *all*) the first one.
                        let src = match &srclang {
                            Some(l) => t
                                .tuvs
                                .iter()
                                .position(|(tl, _)| tl.eq_ignore_ascii_case(l))
                                .or_else(|| {
                                    t.tuvs.iter().position(|(tl, _)| {
                                        primary(tl).eq_ignore_ascii_case(primary(l))
                                    })
                                }),
                            None => (!t.tuvs.is_empty()).then_some(0),
                        };
                        let Some(src) = src else {
                            report.skipped_no_source += 1;
                            continue;
                        };
                        let (src_lang, source) = &t.tuvs[src];
                        let before = report.added;
                        for (i, (tgt_lang, target)) in t.tuvs.iter().enumerate() {
                            if i == src || tgt_lang.eq_ignore_ascii_case(src_lang) {
                                continue;
                            }
                            sink(Entry {
                                src_lang: src_lang.clone(),
                                tgt_lang: tgt_lang.clone(),
                                source: source.clone(),
                                target: target.clone(),
                                client: t.client.clone(),
                                domain: t.domain.clone(),
                                date: t.date.clone(),
                            })?;
                            report.added += 1;
                        }
                        if report.added == before {
                            report.skipped_no_target += 1;
                        }
                    }
                    _ => {}
                }
            }
            _ => {}
        }
    }
    if !saw_root {
        return Err(Error("not a TMX file (no <tmx> root)".into()));
    }
    Ok(report)
}

/// Primary language subtag: `en` of `en-US`.
fn primary(lang: &str) -> &str {
    lang.split(['-', '_']).next().unwrap_or(lang)
}
