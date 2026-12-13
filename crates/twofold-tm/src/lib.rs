//! Translation memory (architecture 4.4): TMX 1.4b import and export, SQLite storage.

use std::collections::{BTreeSet, HashMap};
use std::io::{self, BufRead, Read, Write};
use std::path::Path;

use quick_xml::Reader;
use quick_xml::escape::escape;
use quick_xml::events::{BytesStart, Event};
use rusqlite::{Connection, params};
use twofold_core::{RichText, Run};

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

/// Runs as the inner XML of a TMX `<seg>`: tags as `<bpt>`/`<ept>`/`<ph>` with their id,
/// so [`Entry::source_runs`] gives the same tags back.
pub fn seg_xml(rt: &RichText) -> String {
    let mut out = String::new();
    for r in rt {
        match r {
            Run::Text(t) => out += &escape(t.as_str()),
            Run::Tag { id, kind, .. } => {
                let name = match kind {
                    twofold_core::TagKind::Open => "bpt",
                    twofold_core::TagKind::Close => "ept",
                    twofold_core::TagKind::Standalone => "ph",
                };
                out += &format!("<{name} id=\"{}\"></{name}>", escape(id.as_str()));
            }
        }
    }
    out
}

/// Now as a TMX date, `YYYYMMDDThhmmssZ` (UTC).
pub fn tmx_now() -> String {
    let secs = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let (days, rem) = ((secs / 86400) as i64, secs % 86400);
    // Civil date from days since 1970-01-01 (H. Hinnant's algorithm).
    let z = days + 719468;
    let era = z.div_euclid(146097);
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!(
        "{y:04}{m:02}{d:02}T{:02}{:02}{:02}Z",
        rem / 3600,
        rem / 60 % 60,
        rem % 60
    )
}

/// TMX inline tags (bpt/ept/ph/it/ut) become opaque `Run::Tag`s.
fn seg_runs(xml: &str) -> Result<RichText, Error> {
    twofold_xliff::runs(xml.as_bytes()).map_err(|e| Error(e.0))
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
CREATE INDEX IF NOT EXISTS tu_langs ON tu (src_lang, tgt_lang);";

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

// ponytail: fixed pool size; tuned with bench/ (T-025). Retune there if recall drops.
/// How many of the best tantivy hits are reranked by exact overlap, per wanted result.
const POOL_PER_RESULT: usize = 4;
/// A lookup queries the rarest `QUERY_GRAMS` trigrams of the query, or `QUERY_SHARE`
/// percent of them for long queries, whichever is more.
const QUERY_GRAMS: usize = 20;
const QUERY_SHARE: usize = 30;
/// Tantivy indexing memory per import.
const WRITER_BYTES: usize = 256 << 20;
/// A second writer on the same index (another Twofold process has the memory open) gets a
/// message a translator can act on instead of tantivy's lock error.
fn writer_error(e: tantivy::TantivyError) -> Error {
    match e {
        tantivy::TantivyError::LockFailure(..) => {
            Error("this memory is open in another Twofold process, close it and retry".into())
        }
        e => Error(format!("search index: {e}")),
    }
}

/// tantivy's minimum arena for one indexing thread; plenty for confirms.
const SMALL_WRITER_BYTES: usize = 15_000_000;

/// Candidate retrieval index (architecture 4.4): one document per entry, one term per
/// distinct source trigram, prefixed with the language pair so a lookup is a single OR
/// query that tantivy answers top-k (block-max WAND) without reading every posting.
struct Grams {
    index: tantivy::Index,
    reader: tantivy::IndexReader,
    id: tantivy::schema::Field,
    gram: tantivy::schema::Field,
}

/// `MmapDirectory` that retries a file operation Windows refused with "access denied".
/// Antivirus scanners briefly hold files tantivy has just created or is about to delete;
/// without this, an import fails at random (seen about once in ten test runs).
#[derive(Clone, Debug)]
struct RetryDir(tantivy::directory::MmapDirectory);

fn denied(e: &std::io::Error) -> bool {
    e.kind() == std::io::ErrorKind::PermissionDenied
}

/// Runs `op` up to 20 times, 25 ms apart, while `retry` says the error is transient.
fn with_retry<T, E>(
    mut op: impl FnMut() -> Result<T, E>,
    retry: impl Fn(&E) -> bool,
) -> Result<T, E> {
    for _ in 0..19 {
        match op() {
            Err(e) if retry(&e) => std::thread::sleep(std::time::Duration::from_millis(25)),
            r => return r,
        }
    }
    op()
}

impl tantivy::Directory for RetryDir {
    fn get_file_handle(
        &self,
        path: &Path,
    ) -> Result<
        std::sync::Arc<dyn tantivy::directory::FileHandle>,
        tantivy::directory::error::OpenReadError,
    > {
        use tantivy::directory::error::OpenReadError::IoError;
        with_retry(
            || self.0.get_file_handle(path),
            |e| matches!(e, IoError { io_error, .. } if denied(io_error)),
        )
    }
    fn delete(&self, path: &Path) -> Result<(), tantivy::directory::error::DeleteError> {
        use tantivy::directory::error::DeleteError::IoError;
        with_retry(
            || self.0.delete(path),
            |e| matches!(e, IoError { io_error, .. } if denied(io_error)),
        )
    }
    fn exists(&self, path: &Path) -> Result<bool, tantivy::directory::error::OpenReadError> {
        self.0.exists(path)
    }
    fn open_write(
        &self,
        path: &Path,
    ) -> Result<tantivy::directory::WritePtr, tantivy::directory::error::OpenWriteError> {
        use tantivy::directory::error::OpenWriteError::IoError;
        with_retry(
            || self.0.open_write(path),
            |e| matches!(e, IoError { io_error, .. } if denied(io_error)),
        )
    }
    fn atomic_read(
        &self,
        path: &Path,
    ) -> Result<Vec<u8>, tantivy::directory::error::OpenReadError> {
        self.0.atomic_read(path)
    }
    fn atomic_write(&self, path: &Path, data: &[u8]) -> std::io::Result<()> {
        with_retry(|| self.0.atomic_write(path, data), denied)
    }
    fn sync_directory(&self) -> std::io::Result<()> {
        self.0.sync_directory()
    }
    fn watch(
        &self,
        cb: tantivy::directory::WatchCallback,
    ) -> tantivy::Result<tantivy::directory::WatchHandle> {
        self.0.watch(cb)
    }
}

/// Index term of one trigram: FNV-1a hash of the language pair, then the trigram key.
/// A hash collision between pairs only costs speed: lookup drops other pairs' entries.
fn gram_term(pair_hash: u32, key: i64) -> [u8; 12] {
    let mut t = [0; 12];
    t[..4].copy_from_slice(&pair_hash.to_le_bytes());
    t[4..].copy_from_slice(&key.to_le_bytes());
    t
}

fn pair_hash(pair: &str) -> u32 {
    pair.bytes().fold(0x811c_9dc5, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

impl Grams {
    fn new(dir: Option<&Path>) -> Result<Grams, Error> {
        use tantivy::schema::{BytesOptions, FAST, INDEXED, Schema};
        let mut sb = Schema::builder();
        sb.add_u64_field("id", FAST | INDEXED);
        sb.add_bytes_field("gram", BytesOptions::default().set_indexed());
        let schema = sb.build();
        let index = match dir {
            Some(d) => {
                std::fs::create_dir_all(d)?;
                let open = |schema| {
                    tantivy::Index::open_or_create(
                        RetryDir(tantivy::directory::MmapDirectory::open(d)?),
                        schema,
                    )
                };
                match open(schema.clone()) {
                    // Derived data in an older layout: start over, init() refills it.
                    Err(tantivy::TantivyError::SchemaError(_)) => {
                        std::fs::remove_dir_all(d)?;
                        std::fs::create_dir_all(d)?;
                        open(schema)?
                    }
                    r => r?,
                }
            }
            None => tantivy::Index::create_in_ram(schema),
        };
        let reader = index
            .reader_builder()
            .reload_policy(tantivy::ReloadPolicy::Manual)
            .try_into()?;
        let id = index.schema().get_field("id")?;
        let gram = index.schema().get_field("gram")?;
        Ok(Grams {
            index,
            reader,
            id,
            gram,
        })
    }

    fn doc(&self, id: i64, pair: &str, norm: &str) -> tantivy::TantivyDocument {
        let mut d = tantivy::TantivyDocument::new();
        d.add_u64(self.id, id as u64);
        let h = pair_hash(pair);
        for k in gram_keys(norm) {
            d.add_bytes(self.gram, &gram_term(h, k));
        }
        d
    }

    fn len(&self) -> u64 {
        self.reader.searcher().num_docs()
    }
}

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
    grams: Grams,
    /// The indexing thread `upsert` starts; stopped before imports, which need the writer.
    indexer: Option<Indexer>,
}

impl Drop for Tm {
    fn drop(&mut self) {
        if let Some(ix) = self.indexer.take() {
            ix.stop();
        }
    }
}

enum IndexMsg {
    Add(Box<tantivy::TantivyDocument>),
    Flush(std::sync::mpsc::Sender<()>),
}

/// One small tantivy writer on its own thread: adds, then commits and reloads the reader
/// once per burst of documents.
struct Indexer {
    tx: std::sync::mpsc::Sender<IndexMsg>,
    thread: std::thread::JoinHandle<()>,
}

impl Indexer {
    fn start(g: &Grams) -> Result<Indexer, Error> {
        let mut w = g
            .index
            .writer_with_num_threads::<tantivy::TantivyDocument>(1, SMALL_WRITER_BYTES)
            .map_err(writer_error)?;
        let reader = g.reader.clone();
        let (tx, rx) = std::sync::mpsc::channel::<IndexMsg>();
        let thread = std::thread::spawn(move || {
            let mut waiting = Vec::new();
            while let Ok(first) = rx.recv() {
                let mut dirty = false;
                let mut msg = Some(first);
                while let Some(m) = msg.take().or_else(|| rx.try_recv().ok()) {
                    match m {
                        IndexMsg::Add(d) => {
                            if let Err(e) = w.add_document(*d) {
                                eprintln!("warning: search index: {e}");
                            }
                            dirty = true;
                        }
                        IndexMsg::Flush(done) => waiting.push(done),
                    }
                }
                if dirty && let Err(e) = w.commit().map(|_| ()).and_then(|()| reader.reload()) {
                    eprintln!("warning: search index: {e}");
                }
                for done in waiting.drain(..) {
                    let _ = done.send(());
                }
            }
            let _ = w.wait_merging_threads();
        });
        Ok(Indexer { tx, thread })
    }

    /// Commits what is queued, then ends the thread and its writer.
    fn stop(self) {
        drop(self.tx);
        let _ = self.thread.join();
    }
}

impl Tm {
    /// Opens or creates a memory. The retrieval index lives next to it in `<path>.idx/`.
    pub fn open(path: &Path) -> Result<Tm, Error> {
        let mut dir = path.as_os_str().to_owned();
        dir.push(".idx");
        Self::init(Connection::open(path)?, Grams::new(Some(Path::new(&dir)))?)
    }

    pub fn in_memory() -> Result<Tm, Error> {
        Self::init(Connection::open_in_memory()?, Grams::new(None)?)
    }

    fn init(conn: Connection, grams: Grams) -> Result<Tm, Error> {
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
        // The SQLite postings of memories made before T-025.
        conn.execute_batch("DROP TABLE IF EXISTS post;")?;
        let tm = Tm {
            conn,
            grams,
            indexer: None,
        };
        // An index that does not match the entries (older memory, interrupted import)
        // is rebuilt from the stored normalized sources.
        if tm.grams.len() != tm.len()? as u64 {
            tm.reindex()?;
        }
        Ok(tm)
    }

    fn reindex(&self) -> Result<(), Error> {
        let mut w = self
            .grams
            .index
            .writer::<tantivy::TantivyDocument>(WRITER_BYTES)
            .map_err(writer_error)?;
        w.delete_all_documents()?;
        let mut st = self
            .conn
            .prepare("SELECT id, src_lang, tgt_lang, norm FROM tu")?;
        let mut rows = st.query([])?;
        while let Some(r) = rows.next()? {
            let pair = pair_key(&r.get::<_, String>(1)?, &r.get::<_, String>(2)?);
            w.add_document(self.grams.doc(r.get(0)?, &pair, &r.get::<_, String>(3)?))?;
        }
        w.commit()?;
        self.grams.reader.reload()?;
        Ok(())
    }

    /// Segments in the retrieval index (each commit can add one; merges remove them).
    pub fn index_segments(&self) -> usize {
        self.grams.reader.searcher().segment_readers().len()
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

    /// Stores a translation the human confirmed. An entry with the same languages, source
    /// and context gets the new target and date instead of a second entry.
    pub fn upsert(&mut self, e: &Entry) -> Result<(), Error> {
        // The same source is among its own trigram candidates: no full-table scan.
        // ponytail: over 50 entries with the same normalized source (only numbers differ)
        // can hide it and store a duplicate; add an index on source if that shows up.
        let runs = e.source_runs()?;
        let same = self
            .candidates(&runs, &e.src_lang, &e.tgt_lang, CANDIDATES)?
            .into_iter()
            .find(|c| {
                c.entry.source == e.source
                    && c.entry.context_pre == e.context_pre
                    && c.entry.context_post == e.context_post
            });
        if let Some(c) = same {
            self.conn.execute(
                "UPDATE tu SET target = ?1, date = ?2 WHERE id = ?3",
                params![e.target, e.date, c.id],
            )?;
            return Ok(());
        }
        let norm = normalize(&runs);
        self.conn.execute(
            "INSERT INTO tu (src_lang, tgt_lang, source, target, norm, client, domain, date, ctx_pre, ctx_post)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            params![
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
            ],
        )?;
        let doc = self.grams.doc(
            self.conn.last_insert_rowid(),
            &pair_key(&e.src_lang, &e.tgt_lang),
            &norm,
        );
        // Indexing runs on a background thread: the tantivy commit (an fsync) would
        // otherwise dominate a confirm. SQLite already holds the entry; the index catches
        // up within milliseconds, and an index behind SQLite is rebuilt on the next open.
        let ix = match &self.indexer {
            Some(ix) => ix,
            None => self.indexer.insert(Indexer::start(&self.grams)?),
        };
        ix.tx
            .send(IndexMsg::Add(Box::new(doc)))
            .map_err(|_| Error("search index: indexing thread stopped".into()))?;
        Ok(())
    }

    /// Waits until every upsert so far is searchable.
    pub fn flush(&self) {
        if let Some(ix) = &self.indexer {
            let (tx, rx) = std::sync::mpsc::channel();
            if ix.tx.send(IndexMsg::Flush(tx)).is_ok() {
                let _ = rx.recv();
            }
        }
    }

    /// Streams a TMX file into the memory. All or nothing: on error nothing is stored.
    /// Returns what was added and what was skipped.
    pub fn import_tmx<R: BufRead>(&mut self, r: R) -> Result<Import, Error> {
        // tantivy allows one writer per index.
        if let Some(ix) = self.indexer.take() {
            ix.stop();
        }
        let tx = self.conn.transaction()?;
        let n = {
            let mut ins = tx.prepare(
                "INSERT INTO tu (src_lang, tgt_lang, source, target, norm, client, domain, date, ctx_pre, ctx_post)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)",
            )?;
            let w = self
                .grams
                .index
                .writer::<tantivy::TantivyDocument>(WRITER_BYTES)
                .map_err(writer_error)?;
            let mut index_failed = false;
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
                let pair = pair_key(&e.src_lang, &e.tgt_lang);
                let doc = self.grams.doc(tx.last_insert_rowid(), &pair, &norm);
                w.add_document(doc).inspect_err(|_| index_failed = true)?;
                Ok(())
            });
            let mut w = w;
            let n = match n {
                Ok(n) => n,
                // A dead indexing thread only says "writer killed" to add_document;
                // commit joins the threads and returns the real cause (writing nothing).
                Err(e) if index_failed => {
                    return Err(match w.commit() {
                        Err(cause) => Error(format!("search index: {cause}")),
                        Ok(_) => e,
                    });
                }
                Err(e) => {
                    w.rollback()?;
                    return Err(e);
                }
            };
            w.commit()
                .map_err(|e| Error(format!("search index: {e}")))?;
            // ponytail: two stores, two commits. If SQLite fails after the index commit,
            // the count check in init() rebuilds the index on the next open.
            n
        };
        tx.commit()?;
        self.grams.reader.reload()?;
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
        // Upserts still being indexed must be found (a re-confirm, the next segment).
        self.flush();
        let keys = gram_keys(&normalize(source));
        if keys.is_empty() || limit == 0 {
            return Ok(Vec::new());
        }
        let pair = pair_key(src_lang, tgt_lang);
        use tantivy::query::{BooleanQuery, Occur, Query, TermQuery};
        let searcher = self.grams.reader.searcher();
        let h = pair_hash(&pair);
        // Rarest trigrams only: common ones (" th") say little and cost the most.
        let mut terms: Vec<(u64, tantivy::Term)> = keys
            .iter()
            .map(|&k| {
                let t = tantivy::Term::from_field_bytes(self.grams.gram, &gram_term(h, k));
                Ok((searcher.doc_freq(&t)?, t))
            })
            .collect::<Result<_, Error>>()?;
        terms.retain(|(df, _)| *df > 0);
        terms.sort_by_key(|(df, _)| *df);
        terms.truncate(QUERY_GRAMS.max(terms.len() * QUERY_SHARE / 100));
        let clauses: Vec<(Occur, Box<dyn Query>)> = terms
            .into_iter()
            .map(|(_, t)| {
                let q: Box<dyn Query> =
                    Box::new(TermQuery::new(t, tantivy::schema::IndexRecordOption::Basic));
                (Occur::Should, q)
            })
            .collect();
        let top = searcher.search(
            &BooleanQuery::new(clauses),
            &tantivy::collector::TopDocs::with_limit(limit * POOL_PER_RESULT).order_by_score(),
        )?;
        let mut pool_ids: Vec<i64> = Vec::with_capacity(top.len());
        for (_, addr) in top {
            let col = searcher
                .segment_reader(addr.segment_ord)
                .fast_fields()
                .u64("id")?;
            if let Some(id) = col.first(addr.doc_id) {
                pool_ids.push(id as i64);
            }
        }

        // One query for the pool's normalized sources, one for the winners' entries.
        let ids = |n: usize| vec!["?"; n].join(",");
        let mut scored: Vec<(f64, i64)> = self
            .conn
            .prepare(&format!(
                "SELECT id, norm, src_lang, tgt_lang FROM tu WHERE id IN ({})",
                ids(pool_ids.len())
            ))?
            .query_map(rusqlite::params_from_iter(&pool_ids), |r| {
                Ok((
                    r.get::<_, i64>(0)?,
                    r.get::<_, String>(1)?,
                    pair_key(&r.get::<_, String>(2)?, &r.get::<_, String>(3)?),
                ))
            })?
            .filter(|row| row.as_ref().map_or(true, |r| r.2 == pair))
            .map(|row| {
                let (id, norm, _) = row?;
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
             <header creationtool=\"Twofold\" creationtoolversion=\"{}\" segtype=\"sentence\" \
             o-tmf=\"twofold\" adminlang=\"en-US\" srclang=\"{}\" datatype=\"plaintext\"/>\n <body>\n",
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
