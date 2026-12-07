//! MCP server on stdio (architecture 5.1): exactly 7 tools and 2 resources.
//!
//! Agents see and write inline tags as `{id}` (open), `{/id}` (close) and `{id/}`
//! (standalone), using the ids of the segment's source tags. Every agent write goes through
//! `prevod_core::Project::apply` with `Origin::Agent`, so it is one transaction, always
//! `Draft`, and never touches locked or confirmed segments.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use prevod_core::{Origin, Project, RichText, Run, State, TagKind, Write};
use prevod_qa::{Issue, Severity};
use prevod_xliff::{Edit, Xliff12};
use rmcp::handler::server::{router::tool::ToolRouter, wrapper::Parameters};
use rmcp::model::{
    ListResourcesResult, PaginatedRequestParams, ReadResourceRequestParams, ReadResourceResponse,
    ReadResourceResult, Resource, ResourceContents, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::{
    ErrorData, RoleServer, ServerHandler, ServiceExt, schemars, tool, tool_handler, tool_router,
};
use serde::Deserialize;
use serde_json::{Value, json};

/// What `prevod mcp` was started with.
#[derive(Default)]
pub struct Config {
    pub tm: Option<prevod_tm::Tm>,
    pub terms: prevod_term::Termbase,
    /// The user's style notes, served as `prevod://styleguide`.
    pub styleguide: String,
}

struct Open {
    path: PathBuf,
    /// An SDLPPX package: export writes an SDLRPX.
    package: bool,
    /// Each translatable file: its name (package entry or path) and its parsed document.
    docs: Vec<(String, Xliff12)>,
    project: Project,
    ctx: prevod_qa::Ctx,
    /// Limits from the file, by segment id.
    max_len: BTreeMap<String, usize>,
}

struct State_ {
    cfg: Config,
    open: Option<Open>,
}

#[derive(Clone)]
pub struct Server {
    st: Arc<Mutex<State_>>,
    #[allow(dead_code, reason = "used by the tool_handler macro")]
    tool_router: ToolRouter<Self>,
}

/// Serves MCP on stdin/stdout until the client disconnects.
pub fn serve(cfg: Config) -> Result<(), String> {
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| e.to_string())?;
    rt.block_on(async {
        let service = Server::new(cfg)
            .serve(rmcp::transport::stdio())
            .await
            .map_err(|e| e.to_string())?;
        service.waiting().await.map_err(|e| e.to_string())?;
        Ok(())
    })
}

// ---------- tag text syntax ----------

fn tag_label(kind: TagKind, id: &str) -> String {
    match kind {
        TagKind::Open => format!("{{{id}}}"),
        TagKind::Close => format!("{{/{id}}}"),
        TagKind::Standalone => format!("{{{id}/}}"),
    }
}

/// Runs as agent text: tags become `{id}`, `{/id}`, `{id/}`.
pub fn to_text(rt: &RichText) -> String {
    rt.iter()
        .map(|r| match r {
            Run::Text(t) => t.clone(),
            Run::Tag { id, kind, .. } => tag_label(*kind, id),
        })
        .collect()
}

/// Agent text back to runs. A `{...}` that names one of the source's tags becomes that tag
/// (its original XML is reused); any other brace text stays literal.
pub fn from_text(text: &str, source: &RichText) -> RichText {
    let tags: Vec<(String, &Run)> = source
        .iter()
        .filter_map(|r| match r {
            Run::Tag { id, kind, .. } => Some((tag_label(*kind, id), r)),
            Run::Text(_) => None,
        })
        .collect();
    let mut out = Vec::new();
    let mut buf = String::new();
    let mut rest = text;
    while !rest.is_empty() {
        if let Some((label, run)) = tags.iter().find(|(l, _)| rest.starts_with(l.as_str())) {
            if !buf.is_empty() {
                out.push(Run::Text(std::mem::take(&mut buf)));
            }
            out.push((*run).clone());
            rest = &rest[label.len()..];
        } else {
            let c = rest.chars().next().unwrap();
            buf.push(c);
            rest = &rest[c.len_utf8()..];
        }
    }
    if !buf.is_empty() {
        out.push(Run::Text(buf));
    }
    out
}

fn state_name(s: State) -> &'static str {
    match s {
        State::New => "new",
        State::Draft => "draft",
        State::Translated => "translated",
        State::Confirmed => "confirmed",
        State::Rejected => "rejected",
    }
}

fn issue_json(id: &str, i: &Issue) -> Value {
    json!({
        "segment": id,
        "code": i.code,
        "severity": if i.severity == Severity::Blocker { "blocker" } else { "warning" },
        "message": i.message,
        "suggestion": i.suggestion,
    })
}

// ---------- tool parameters ----------

#[derive(Deserialize, schemars::JsonSchema)]
pub struct OpenArgs {
    /// Path of an XLIFF 1.2/2.x, SDLXLIFF or MQXLIFF file, or an SDLPPX package.
    pub path: String,
}

#[derive(Deserialize, schemars::JsonSchema, Default)]
pub struct Filter {
    /// Only segments in this state: new, draft, translated, confirmed, rejected.
    pub state: Option<String>,
    /// Only segments whose source or target contains this text (case-insensitive).
    pub text: Option<String>,
    /// Only segments with a QA issue of this code, e.g. "tag-missing".
    pub qa_code: Option<String>,
    /// Only segments whose best memory match is at least this score (needs a TM).
    pub min_match: Option<u8>,
}

#[derive(Deserialize, schemars::JsonSchema)]
pub struct QueryArgs {
    #[serde(default)]
    pub filter: Filter,
    /// First result to return (default 0).
    #[serde(default)]
    pub offset: usize,
    /// Page size (default 50, at most 200).
    pub limit: Option<usize>,
}

#[derive(Deserialize, schemars::JsonSchema)]
pub struct LookupArgs {
    /// Text to look up. Either this or segment_id.
    pub text: Option<String>,
    /// Look up this segment's source (its neighbours give 101% context matches).
    pub segment_id: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
pub struct WriteItem {
    pub id: String,
    /// Target text with tags as {id}, {/id}, {id/}.
    pub target: String,
    /// Accepted but not stored yet: file formats differ in where notes go.
    pub note: Option<String>,
}

#[derive(Deserialize, schemars::JsonSchema)]
pub struct WriteArgs {
    /// All writes are one transaction: if one fails, nothing is written.
    pub tx: Vec<WriteItem>,
}

#[derive(Deserialize, schemars::JsonSchema)]
pub struct QaArgs {
    /// Segment ids to check; omit for the whole file.
    pub scope: Option<Vec<String>>,
}

#[derive(Deserialize, schemars::JsonSchema)]
pub struct UndoArgs {
    pub tx_id: u64,
}

#[derive(Deserialize, schemars::JsonSchema)]
pub struct ExportArgs {
    /// Where to write the file (an .sdlrpx for a package). An existing file there is backed up first.
    pub dest: String,
    /// Export even with blocking QA issues.
    #[serde(default)]
    pub force: bool,
}

// ---------- server ----------

impl Server {
    pub fn new(cfg: Config) -> Server {
        Server {
            st: Arc::new(Mutex::new(State_ { cfg, open: None })),
            tool_router: Self::tool_router(),
        }
    }

    fn with<T>(&self, f: impl FnOnce(&mut State_) -> Result<T, String>) -> Result<T, String> {
        let mut st = self
            .st
            .lock()
            .map_err(|_| "server state poisoned".to_string())?;
        f(&mut st)
    }
}

fn open_of(st: &mut State_) -> Result<&mut Open, String> {
    st.open
        .as_mut()
        .ok_or_else(|| "no project open: call project_open first".to_string())
}

/// Segment id as agents see it: plain in a single file, `<file number>:<id>` in a package.
fn seg_id(package: bool, file: usize, id: &str) -> String {
    if package {
        format!("{}:{id}", file + 1)
    } else {
        id.to_string()
    }
}

fn summary(o: &Open) -> Value {
    let segs = o
        .project
        .files
        .iter()
        .flat_map(|f| &f.units)
        .flat_map(|u| &u.segments);
    let mut by_state = BTreeMap::new();
    for s in segs.clone() {
        *by_state.entry(state_name(s.state)).or_insert(0) += 1;
    }
    json!({
        "path": o.path.display().to_string(),
        "package": o.package,
        "files": o.docs.iter().enumerate().map(|(i, (name, d))| json!({
            "file": i + 1,
            "name": name,
            "format": format!("{:?}", d.format),
            "segments": d.segments.len(),
        })).collect::<Vec<_>>(),
        "source_language": o.ctx.src_lang,
        "target_language": o.ctx.tgt_lang,
        "segments": segs.count(),
        "by_state": by_state,
        "transactions": o.project.undo_log.iter().map(|t| t.id).collect::<Vec<_>>(),
    })
}

fn segments(o: &Open) -> impl Iterator<Item = &prevod_core::Segment> {
    o.project
        .files
        .iter()
        .flat_map(|f| &f.units)
        .flat_map(|u| &u.segments)
}

/// Every QA issue for the given segments (all when `scope` is None), file-level checks included.
fn qa(o: &Open, scope: Option<&[String]>) -> Vec<(String, Issue)> {
    let in_scope = |id: &str| scope.is_none_or(|s| s.iter().any(|x| x == id));
    let mut out = Vec::new();
    for s in segments(o).filter(|s| in_scope(&s.id)) {
        let mut issues = prevod_qa::check(&s.source, &s.target, &o.ctx);
        if let Some(&max) = o.max_len.get(&s.id) {
            issues.extend(prevod_qa::length(&s.target, max));
        }
        out.extend(issues.into_iter().map(|i| (s.id.clone(), i)));
    }
    let all = segments(o).map(|s| (s.id.as_str(), &s.source, &s.target));
    for (id, i) in prevod_qa::inconsistent(all) {
        if in_scope(id) {
            out.push((id.to_string(), i));
        }
    }
    out
}

fn best_match(st: &State_, o: &Open, source: &RichText) -> Result<Vec<Value>, String> {
    let Some(tm) = &st.cfg.tm else {
        return Ok(vec![]);
    };
    lookup_tm(tm, source, &o.ctx.src_lang, &o.ctx.tgt_lang, (None, None))
}

fn lookup_tm(
    tm: &prevod_tm::Tm,
    q: &RichText,
    src: &str,
    tgt: &str,
    (prev, next): (Option<&str>, Option<&str>),
) -> Result<Vec<Value>, String> {
    let mut found = Vec::new();
    for c in tm
        .candidates(q, src, tgt, prevod_tm::CANDIDATES)
        .map_err(|e| e.0)?
    {
        let source = c.entry.source_runs().map_err(|e| e.0)?;
        let m = prevod_tm::score(q, &source, c.entry.same_context(prev, next));
        if m.score >= prevod_tm::MIN_SCORE {
            let target = c.entry.target_runs().map_err(|e| e.0)?;
            let diff: Vec<Value> = m
                .diff
                .iter()
                .map(|d| match d {
                    prevod_tm::Diff::Same(w) => json!({"same": w}),
                    prevod_tm::Diff::Added(w) => json!({"added": w}),
                    prevod_tm::Diff::Removed(w) => json!({"removed": w}),
                })
                .collect();
            found.push((
                m.score,
                json!({
                    "score": m.score,
                    "source": to_text(&source),
                    "target": to_text(&target),
                    "diff": diff,
                }),
            ));
        }
    }
    found.sort_by_key(|f| std::cmp::Reverse(f.0));
    Ok(found.into_iter().take(5).map(|f| f.1).collect())
}

fn text_plain(rt: &RichText) -> String {
    prevod_qa::text(rt)
}

fn pretty(v: Value) -> String {
    serde_json::to_string_pretty(&v).unwrap_or_default()
}

#[tool_router]
impl Server {
    #[tool(
        description = "Open an XLIFF 1.2/2.x, SDLXLIFF or MQXLIFF file, or a Trados SDLPPX package. Returns a summary: files, languages, segment counts by state. In a package, segment ids are <file number>:<id>. Replaces any open project."
    )]
    fn project_open(&self, Parameters(a): Parameters<OpenArgs>) -> Result<String, String> {
        self.with(|st| {
            let path = PathBuf::from(&a.path);
            let package = a.path.to_ascii_lowercase().ends_with(".sdlppx");
            let mut docs = Vec::new();
            if package {
                let mut pkg =
                    prevod_pkg::Package::open(&path).map_err(|e| format!("{}: {e}", a.path))?;
                for name in pkg.sdlxliff_names() {
                    let bytes = pkg.read(&name).map_err(|e| format!("{name}: {e}"))?;
                    docs.push((
                        name.clone(),
                        Xliff12::parse(bytes).map_err(|e| format!("{name}: {}", e.0))?,
                    ));
                }
                if docs.is_empty() {
                    return Err(format!("{}: no .sdlxliff files in the package", a.path));
                }
            } else {
                let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", a.path))?;
                docs.push((
                    a.path.clone(),
                    Xliff12::parse(bytes).map_err(|e| format!("{}: {}", a.path, e.0))?,
                ));
            }
            let first = &docs[0].1;
            let ctx = prevod_qa::Ctx {
                src_lang: first.src_lang.clone().unwrap_or_default(),
                tgt_lang: first.tgt_lang.clone().unwrap_or_default(),
                terms: st.cfg.terms.clone(),
            };
            let mut project = Project::default();
            project.src_lang = ctx.src_lang.clone();
            project.tgt_lang = ctx.tgt_lang.clone();
            let mut max_len = BTreeMap::new();
            for (fi, (name, doc)) in docs.iter().enumerate() {
                let units = doc
                    .segments
                    .iter()
                    .map(|s| {
                        let id = seg_id(package, fi, &s.id);
                        if let Some(m) = s.max_len {
                            max_len.insert(id.clone(), m);
                        }
                        prevod_core::Unit {
                            id: id.clone(),
                            segments: vec![prevod_core::Segment {
                                id,
                                source: s.source.clone(),
                                target: s.target.clone().unwrap_or_default(),
                                state: s.state,
                                provenance: vec![],
                                locked: s.locked,
                            }],
                            notes: vec![],
                            context: Default::default(),
                        }
                    })
                    .collect();
                project.files.push(prevod_core::File {
                    path: name.clone(),
                    format: doc.format,
                    units,
                });
            }
            let open = Open {
                path,
                package,
                docs,
                project,
                ctx,
                max_len,
            };
            let out = pretty(summary(&open));
            st.open = Some(open);
            Ok(out)
        })
    }

    #[tool(
        description = "List segments, filtered by state, text, QA issue code or minimum memory match; paginated. Tags appear as {id}, {/id}, {id/}."
    )]
    fn segments_query(&self, Parameters(a): Parameters<QueryArgs>) -> Result<String, String> {
        self.with(|st| {
            let o = st
                .open
                .as_ref()
                .ok_or("no project open: call project_open first")?;
            let f = &a.filter;
            let issues = f.qa_code.as_ref().map(|_| qa(o, None));
            let text = f.text.as_ref().map(|t| t.to_lowercase());
            let mut hits = Vec::new();
            for s in segments(o) {
                if f.state.as_deref().is_some_and(|w| w != state_name(s.state)) {
                    continue;
                }
                if let Some(t) = &text {
                    let hay = format!("{}\n{}", text_plain(&s.source), text_plain(&s.target))
                        .to_lowercase();
                    if !hay.contains(t.as_str()) {
                        continue;
                    }
                }
                if let (Some(code), Some(iss)) = (&f.qa_code, &issues)
                    && !iss.iter().any(|(id, i)| *id == s.id && i.code == code)
                {
                    continue;
                }
                let mut entry = json!({
                    "id": s.id,
                    "state": state_name(s.state),
                    "locked": s.locked,
                    "source": to_text(&s.source),
                    "target": to_text(&s.target),
                });
                if let Some(min) = f.min_match {
                    // ponytail: one TM lookup per segment; fine for one file, slow for 10k.
                    let best = best_match(st, o, &s.source)?;
                    let score = best.first().and_then(|m| m["score"].as_u64()).unwrap_or(0);
                    if score < u64::from(min) {
                        continue;
                    }
                    entry["best_match"] = json!(score);
                }
                hits.push(entry);
            }
            let limit = a.limit.unwrap_or(50).min(200);
            let total = hits.len();
            let page: Vec<Value> = hits.into_iter().skip(a.offset).take(limit).collect();
            Ok(pretty(
                json!({"total": total, "offset": a.offset, "segments": page}),
            ))
        })
    }

    #[tool(
        description = "Memory matches (score, source, target, word diff) and glossary hits for a text or a segment. Needs prevod mcp --tm for memory matches."
    )]
    fn tm_lookup(&self, Parameters(a): Parameters<LookupArgs>) -> Result<String, String> {
        self.with(|st| {
            let o = st.open.as_ref().ok_or("no project open: call project_open first")?;
            let (q, prev, next) = match (&a.segment_id, &a.text) {
                (Some(id), _) => {
                    let all: Vec<_> = segments(o).collect();
                    let i = all
                        .iter()
                        .position(|s| s.id == *id)
                        .ok_or_else(|| format!("no segment {id}"))?;
                    let near = |j: Option<usize>| j.and_then(|j| all.get(j)).map(|s| text_plain(&s.source));
                    (all[i].source.clone(), near(i.checked_sub(1)), near(Some(i + 1)))
                }
                (None, Some(t)) => (vec![Run::Text(t.clone())], None, None),
                (None, None) => return Err("give text or segment_id".into()),
            };
            let matches = match &st.cfg.tm {
                Some(tm) => lookup_tm(tm, &q, &o.ctx.src_lang, &o.ctx.tgt_lang, (prev.as_deref(), next.as_deref()))?,
                None => vec![],
            };
            let terms: Vec<Value> = st
                .cfg
                .terms
                .lookup(&text_plain(&q), &o.ctx.src_lang, &o.ctx.tgt_lang)
                .into_iter()
                .map(|h| {
                    json!({
                        "source": h.source,
                        "targets": h.targets.iter().map(|t| json!({"text": t.text, "forbidden": t.forbidden})).collect::<Vec<_>>(),
                    })
                })
                .collect();
            Ok(pretty(json!({"matches": matches, "terms": terms})))
        })
    }

    #[tool(
        description = "Write targets as ONE transaction, always saved as draft (never confirmed). Locked or confirmed segments are refused and then nothing is written. Returns the transaction id and the QA issues of the written segments."
    )]
    fn segments_write(&self, Parameters(a): Parameters<WriteArgs>) -> Result<String, String> {
        self.with(|st| {
            let o = open_of(st)?;
            let mut writes = Vec::new();
            for w in &a.tx {
                let seg = o
                    .project
                    .segment(&w.id)
                    .ok_or_else(|| format!("no segment {}", w.id))?;
                writes.push(Write {
                    segment_id: w.id.clone(),
                    target: from_text(&w.target, &seg.source),
                    state: State::Draft,
                });
            }
            let tx = o
                .project
                .apply(Origin::Agent, writes)
                .map_err(|e| format!("nothing written: {e:?}"))?;
            let ids: Vec<String> = a.tx.iter().map(|w| w.id.clone()).collect();
            let issues: Vec<Value> = qa(o, Some(&ids))
                .iter()
                .map(|(id, i)| issue_json(id, i))
                .collect();
            let notes = a.tx.iter().filter(|w| w.note.is_some()).count();
            Ok(pretty(json!({
                "tx_id": tx,
                "written": ids.len(),
                "state": "draft",
                "issues": issues,
                "notes_not_stored": notes,
            })))
        })
    }

    #[tool(
        description = "Run QA on the open file (or the given segment ids). Returns issues grouped by code and the number of blockers."
    )]
    fn qa_run(&self, Parameters(a): Parameters<QaArgs>) -> Result<String, String> {
        self.with(|st| {
            let o = open_of(st)?;
            let found = qa(o, a.scope.as_deref());
            let blockers = found
                .iter()
                .filter(|(_, i)| i.severity == Severity::Blocker)
                .count();
            let mut by_code: BTreeMap<&str, Vec<Value>> = BTreeMap::new();
            for (id, i) in &found {
                by_code.entry(i.code).or_default().push(issue_json(id, i));
            }
            Ok(pretty(
                json!({"blockers": blockers, "total": found.len(), "by_code": by_code}),
            ))
        })
    }

    #[tool(
        description = "Roll back an agent transaction by id. Refused if a segment changed after it."
    )]
    fn undo(&self, Parameters(a): Parameters<UndoArgs>) -> Result<String, String> {
        self.with(|st| {
            let o = open_of(st)?;
            if o.project
                .undo_log
                .iter()
                .any(|t| t.id == a.tx_id && t.origin != Origin::Agent)
            {
                return Err(format!("transaction {} was not made by an agent", a.tx_id));
            }
            o.project.undo(a.tx_id).map_err(|e| format!("{e:?}"))?;
            Ok(pretty(json!({"undone": a.tx_id})))
        })
    }

    #[tool(
        description = "Write the file with all changes to dest; for an SDLPPX package, write the SDLRPX return package (only changed files replaced). Refuses while blocking QA issues exist unless force is true. An existing file at dest is backed up first."
    )]
    fn export(&self, Parameters(a): Parameters<ExportArgs>) -> Result<String, String> {
        self.with(|st| {
            let o = open_of(st)?;
            let blockers = qa(o, None)
                .into_iter()
                .filter(|(_, i)| i.severity == Severity::Blocker)
                .count();
            if blockers > 0 && !a.force {
                return Err(format!(
                    "refused: {blockers} blocking QA issue(s); fix them (qa_run) or set force"
                ));
            }
            // Changed segments per file; no target and an empty target are the same.
            let mut changed = std::collections::HashMap::new();
            let mut n = 0;
            for (fi, (name, doc)) in o.docs.iter().enumerate() {
                let edits: Vec<Edit> = doc
                    .segments
                    .iter()
                    .filter_map(|orig| {
                        let s = o.project.segment(&seg_id(o.package, fi, &orig.id))?;
                        let before = orig.target.clone().unwrap_or_default();
                        (s.target != before || s.state != orig.state).then(|| Edit {
                            id: orig.id.clone(),
                            target: s.target.clone(),
                            state: s.state,
                        })
                    })
                    .collect();
                if !edits.is_empty() || !o.package {
                    n += edits.len();
                    changed.insert(name.clone(), doc.save(&edits).map_err(|e| e.0)?);
                }
            }
            let dest = Path::new(&a.dest);
            let backup = if o.package {
                // Only changed entries get new bytes; everything else is copied verbatim.
                prevod_pkg::build_return(&o.path, dest, &changed).map_err(|e| e.to_string())?
            } else {
                let bytes = changed.into_values().next().unwrap_or_default();
                let b = if dest.exists() {
                    Some(prevod_pkg::backup(dest).map_err(|e| e.to_string())?)
                } else {
                    None
                };
                std::fs::write(dest, bytes).map_err(|e| format!("{}: {e}", a.dest))?;
                b
            };
            let backup = backup.map(|b| b.display().to_string());
            let edits = vec![(); n];
            Ok(pretty(json!({
                "dest": a.dest,
                "changed_segments": edits.len(),
                "blockers": blockers,
                "backup": backup,
            })))
        })
    }
}

const SUMMARY_URI: &str = "prevod://project/summary";
const STYLE_URI: &str = "prevod://styleguide";

#[tool_handler]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .build(),
        )
        .with_instructions(
            "Prevod: open a file, query segments, look up memory and glossary, write drafts \
                 (one transaction each), run QA, then hand back to the human, who confirms. \
                 Tags are {id}, {/id}, {id/}; keep every source tag.",
        )
    }

    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        let res = |uri: &str, name: &str| Resource::new(uri, name);
        Ok(ListResourcesResult::with_all_items(vec![
            res(SUMMARY_URI, "project summary"),
            res(STYLE_URI, "style guide"),
        ]))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let text = self
            .with(|st| match request.uri.as_str() {
                SUMMARY_URI => Ok(match &st.open {
                    Some(o) => pretty(summary(o)),
                    None => pretty(json!({"open": false})),
                }),
                STYLE_URI => Ok(st.cfg.styleguide.clone()),
                _ => Err(format!("no resource {}", request.uri)),
            })
            .map_err(|e| ErrorData::resource_not_found(e, None))?;
        Ok(ReadResourceResult::new(vec![ResourceContents::text(text, request.uri.clone())]).into())
    }
}
