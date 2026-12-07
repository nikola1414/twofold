//! Translation memory (architecture 4.4): TMX 1.4b import and export, SQLite storage.

use std::collections::{BTreeSet, HashMap};
use std::io::{self, BufRead, Read, Write};
use std::path::Path;

use prevod_core::{RichText, Run};
use quick_xml::Reader;
use quick_xml::escape::escape;
use quick_xml::events::{BytesStart, Event};
use rusqlite::{Connection, params};

mod score;
pub use score::{Band, Diff, MIN_SCORE, Match, score};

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
    /// Source of the previous and next segment when the entry was stored, from the TMX
    /// props `x-context-pre` / `x-context-post`. Used for 101% matches.
    pub context_pre: Option<String>,
    pub context_post: Option<String>,
}

impl Entry {
    pub fn source_runs(&self) -> Result<RichText, Error> {
        seg_runs(&self.source)
    }
    pub fn target_runs(&self) -> Result<RichText, Error> {
        seg_runs(&self.target)
    }

    /// True when the entry has stored context and every stored side equals the query's
    /// neighbour (`prev`/`next` source text). Whitespace is collapsed before comparing.
    pub fn same_context(&self, prev: Option<&str>, next: Option<&str>) -> bool {
        let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
        let side = |stored: &Option<String>, q: Option<&str>| match stored {
            None => true,
            Some(c) => q.is_some_and(|q| norm(q) == norm(c)),
        };
        (self.context_pre.is_some() || self.context_post.is_some())
            && side(&self.context_pre, prev)
            && side(&self.context_post, next)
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

/// Distinct character trigrams of a normalized string, padded with a space at each end.
pub fn trigrams(norm: &str) -> BTreeSet<String> {
    let chars: Vec<char> = format!(" {norm} ").chars().collect();
    chars.windows(3).map(|w| w.iter().collect()).collect()
}

/// How many candidates retrieval returns by default (architecture 4.4).
pub const CANDIDATES: usize = 50;

/// A memory entry that shares trigrams with the query.
#[derive(Debug, Clone, PartialEq)]
pub struct Candidate {
    pub id: i64,
    pub entry: Entry,
    /// Dice coefficient of the trigram sets, 0.0 to 1.0. For ranking only; T-017 scores.
    pub overlap: f64,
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
    date TEXT,
    ctx_pre TEXT,
    ctx_post TEXT
);
CREATE INDEX IF NOT EXISTS tu_langs ON tu (src_lang, tgt_lang);
-- Inverted index: per language pair and trigram of the normalized source, the ids of the
-- entries containing it, as little-endian u32s in ascending order. One import may add
-- several rows for the same key (one per flush); a lookup reads them all.
CREATE TABLE IF NOT EXISTS post (
    pair TEXT NOT NULL,
    gram INTEGER NOT NULL,
    n INTEGER NOT NULL,
    ids BLOB NOT NULL
);
CREATE INDEX IF NOT EXISTS post_key ON post (pair, gram);";

/// Index key of a language pair: lowercase, so `en-US` and `en-us` are the same memory.
fn pair_key(src_lang: &str, tgt_lang: &str) -> String {
    format!("{}|{}", src_lang.to_lowercase(), tgt_lang.to_lowercase())
}

/// The trigrams of `trigrams()` as sorted, distinct integer keys (three 21-bit code points).
fn gram_keys(norm: &str) -> Vec<i64> {
    let chars: Vec<char> = std::iter::once(' ')
        .chain(norm.chars())
        .chain(std::iter::once(' '))
        .collect();
    let mut keys: Vec<i64> = chars
        .windows(3)
        .map(|w| ((w[0] as i64) << 42) | ((w[1] as i64) << 21) | w[2] as i64)
        .collect();
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// Shared elements of two sorted, distinct key lists.
fn shared(a: &[i64], b: &[i64]) -> usize {
    let (mut i, mut j, mut n) = (0, 0, 0);
    while i < a.len() && j < b.len() {
        match a[i].cmp(&b[j]) {
            std::cmp::Ordering::Less => i += 1,
            std::cmp::Ordering::Greater => j += 1,
            std::cmp::Ordering::Equal => {
                n += 1;
                i += 1;
                j += 1;
            }
        }
    }
    n
}

/// Postings buffered during an import before they are written as blobs.
type Postings = HashMap<String, HashMap<i64, Vec<u32>>>;

fn flush(tx: &rusqlite::Transaction, buf: &mut Postings) -> Result<(), Error> {
    let mut ins =
        tx.prepare_cached("INSERT INTO post (pair, gram, n, ids) VALUES (?1, ?2, ?3, ?4)")?;
    for (pair, grams) in buf.drain() {
        for (gram, ids) in grams {
            let blob: Vec<u8> = ids.iter().flat_map(|i| i.to_le_bytes()).collect();
            ins.execute(params![pair, gram, ids.len() as i64, blob])?;
        }
    }
    Ok(())
}

/// Flush the postings buffer after this many buffered ids (4 bytes each).
const FLUSH_IDS: usize = 4_000_000;
// ponytail: fixed knobs tuned with bench/ (T-021): 100k p50 4.5 ms, 1M p50 12.5 ms, full
// near-match recall on both. Retune with bench/ if the corpus shape changes; tantivy
// (architecture 4.4) only if 5M misses its targets.
/// A lookup reads the rarest trigrams of the query, at least `MIN_GRAMS` of them, then
/// more only while fewer than `POSTINGS_BUDGET` ids have been read.
const MIN_GRAMS: usize = 10;
const POSTINGS_BUDGET: i64 = 30_000;
/// How many of the best trigram-count hits are reranked by exact overlap, per wanted result.
const POOL_PER_RESULT: usize = 4;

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
        // Lookups read many small rows: keep pages in memory, map the file.
        conn.execute_batch("PRAGMA cache_size = -131072; PRAGMA mmap_size = 1073741824;")?;
        conn.execute_batch(SCHEMA)?;
        // Memories created before context was stored.
        let has_ctx: bool = conn.query_row(
            "SELECT count(*) FROM pragma_table_info('tu') WHERE name = 'ctx_pre'",
            [],
            |r| r.get::<_, i64>(0).map(|n| n > 0),
        )?;
        if !has_ctx {
            conn.execute_batch(
                "ALTER TABLE tu ADD COLUMN ctx_pre TEXT; ALTER TABLE tu ADD COLUMN ctx_post TEXT;",
            )?;
        }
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

    /// Distinct (source, target) language pairs, sorted.
    pub fn pairs(&self) -> Result<Vec<(String, String)>, Error> {
        let mut st = self
            .conn
            .prepare("SELECT DISTINCT src_lang, tgt_lang FROM tu ORDER BY 1, 2")?;
        let rows = st.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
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
            "SELECT src_lang, tgt_lang, source, target, client, domain, date, ctx_pre, ctx_post FROM tu ORDER BY id",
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
                context_pre: r.get(7)?,
                context_post: r.get(8)?,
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
                "INSERT INTO tu (src_lang, tgt_lang, source, target, norm, client, domain, date, ctx_pre, ctx_post)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;
            let mut buf = Postings::new();
            let mut buffered = 0;
            let n = read_tmx(r, |e| {
                let norm = normalize(&e.source_runs()?);
                ins.execute(params![
                    e.src_lang,
                    e.tgt_lang,
                    e.source,
                    e.target,
                    norm,
                    e.client,
                    e.domain,
                    e.date,
                    e.context_pre,
                    e.context_post
                ])?;
                let id = u32::try_from(tx.last_insert_rowid())
                    .map_err(|_| Error("memory full: more than 4 billion entries".into()))?;
                let grams = buf.entry(pair_key(&e.src_lang, &e.tgt_lang)).or_default();
                for g in gram_keys(&norm) {
                    grams.entry(g).or_default().push(id);
                    buffered += 1;
                }
                if buffered >= FLUSH_IDS {
                    flush(&tx, &mut buf)?;
                    buffered = 0;
                }
                Ok(())
            })?;
            flush(&tx, &mut buf)?;
            n
        };
        tx.commit()?;
        Ok(n)
    }

    /// Up to `limit` entries for this language pair whose normalized source shares
    /// the most trigrams with `source`, best first.
    pub fn candidates(
        &self,
        source: &RichText,
        src_lang: &str,
        tgt_lang: &str,
        limit: usize,
    ) -> Result<Vec<Candidate>, Error> {
        let keys = gram_keys(&normalize(source));
        if keys.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let pair = pair_key(src_lang, tgt_lang);

        // Document frequency of each query trigram in this language pair.
        let marks: Vec<String> = (2..2 + keys.len()).map(|i| format!("?{i}")).collect();
        let sql = format!(
            "SELECT gram, sum(n) FROM post WHERE pair = ?1 AND gram IN ({}) GROUP BY gram",
            marks.join(",")
        );
        let mut args: Vec<rusqlite::types::Value> = vec![pair.clone().into()];
        args.extend(keys.iter().map(|&k| k.into()));
        let mut df: Vec<(i64, i64)> = self
            .conn
            .prepare(&sql)?
            .query_map(rusqlite::params_from_iter(args), |r| {
                Ok((r.get(1)?, r.get(0)?))
            })?
            .collect::<Result<_, _>>()?;
        // Rarest first, within the budget (always at least one): common trigrams such as
        // " th" say little and cost the most.
        df.sort();
        let mut counts: HashMap<u32, u32> = HashMap::new();
        let mut read = 0;
        let mut st = self
            .conn
            .prepare_cached("SELECT ids FROM post WHERE pair = ?1 AND gram = ?2")?;
        for (used, (n, gram)) in df.into_iter().enumerate() {
            if used >= MIN_GRAMS && read + n > POSTINGS_BUDGET {
                break;
            }
            read += n;
            let mut rows = st.query(params![pair, gram])?;
            while let Some(r) = rows.next()? {
                let blob: Vec<u8> = r.get(0)?;
                for id in blob.as_chunks::<4>().0 {
                    *counts.entry(u32::from_le_bytes(*id)).or_default() += 1;
                }
            }
        }

        // Rerank the best hits by exact trigram overlap (Dice).
        let mut pool: Vec<(u32, u32)> = counts.into_iter().collect();
        let keep = (limit * POOL_PER_RESULT).min(pool.len());
        if keep < pool.len() {
            pool.select_nth_unstable_by(keep, |a, b| b.1.cmp(&a.1).then(a.0.cmp(&b.0)));
            pool.truncate(keep);
        }
        // One query for the pool's normalized sources, one for the winners' entries.
        let ids = |n: usize| vec!["?"; n].join(",");
        let pool_ids: Vec<i64> = pool.iter().map(|&(id, _)| id.into()).collect();
        let mut scored: Vec<(f64, i64)> = self
            .conn
            .prepare(&format!(
                "SELECT id, norm FROM tu WHERE id IN ({})",
                ids(pool_ids.len())
            ))?
            .query_map(rusqlite::params_from_iter(&pool_ids), |r| {
                Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
            })?
            .map(|row| {
                let (id, norm) = row?;
                let grams = gram_keys(&norm);
                let overlap =
                    2.0 * shared(&grams, &keys) as f64 / (grams.len() + keys.len()) as f64;
                Ok((overlap, id))
            })
            .collect::<Result<_, Error>>()?;
        scored.sort_by(|a, b| b.0.total_cmp(&a.0).then(a.1.cmp(&b.1)));
        scored.truncate(limit);
        let win: Vec<i64> = scored.iter().map(|s| s.1).collect();
        let mut entries: HashMap<i64, Entry> = self
            .conn
            .prepare(&format!(
                "SELECT id, src_lang, tgt_lang, source, target, client, domain, date, ctx_pre, ctx_post                  FROM tu WHERE id IN ({})",
                ids(win.len())
            ))?
            .query_map(rusqlite::params_from_iter(&win), |r| {
                Ok((
                    r.get(0)?,
                    Entry {
                        src_lang: r.get(1)?,
                        tgt_lang: r.get(2)?,
                        source: r.get(3)?,
                        target: r.get(4)?,
                        client: r.get(5)?,
                        domain: r.get(6)?,
                        date: r.get(7)?,
                        context_pre: r.get(8)?,
                        context_post: r.get(9)?,
                    },
                ))
            })?
            .collect::<Result<_, _>>()?;
        Ok(scored
            .into_iter()
            .filter_map(|(overlap, id)| {
                Some(Candidate {
                    id,
                    entry: entries.remove(&id)?,
                    overlap,
                })
            })
            .collect())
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
            for (kind, v) in [
                ("x-client", &e.client),
                ("x-domain", &e.domain),
                ("x-context-pre", &e.context_pre),
                ("x-context-post", &e.context_post),
            ] {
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
    context_pre: Option<String>,
    context_post: Option<String>,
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
                                "x-context-pre" => t.context_pre = Some(v),
                                "x-context-post" => t.context_post = Some(v),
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
                                context_pre: t.context_pre.clone(),
                                context_post: t.context_post.clone(),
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
