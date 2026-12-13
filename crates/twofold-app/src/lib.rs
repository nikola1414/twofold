//! Commands behind the desktop editor. All logic lives here; the UI only calls these.

use std::path::{Path, PathBuf};

use std::collections::{BTreeMap, HashMap};

use twofold_core::{Origin, RichText, Segment, State, TxId, Write, from_tag_text, to_tag_text};
use twofold_project::{Opened, Saved, seg_id};

/// One row of the two-column editor. Tags are shown as `{id}`, `{/id}`, `{id/}`.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Row {
    /// `<id>` for a single file, `<file number>:<id>` in a package (as in MCP).
    pub id: String,
    pub source: String,
    pub target: String,
    pub state: &'static str,
    pub match_pct: Option<u8>,
    pub locked: bool,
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

/// `twofold.json` in the opened file's folder. Relative paths are from that folder.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Translation memory (.sqlite, as written by `twofold tm import`).
    pub tm: Option<PathBuf>,
    /// Glossary (.tbx or .csv).
    pub glossary: Option<PathBuf>,
    /// Pretranslate provider: `ollama:<model>` or `openai:<model>`.
    pub provider: Option<String>,
    /// Overrides the provider's default endpoint.
    pub endpoint: Option<String>,
    /// Style notes sent with every MT request.
    pub styleguide: Option<PathBuf>,
    /// Hunspell dictionary (`x.dic`, with `x.aff` next to it) for spelling issues.
    pub dictionary: Option<PathBuf>,
}

pub const SETTINGS_FILE: &str = "twofold.json";

impl Settings {
    /// The settings next to `file`; defaults when there is no settings file.
    pub fn for_file(file: &Path) -> Result<Settings, String> {
        let dir = file.parent().unwrap_or(Path::new("."));
        let path = dir.join(SETTINGS_FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Settings::default()),
            Err(e) => return Err(format!("{}: {e}", path.display())),
        };
        let mut s: Settings =
            serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
        for p in [
            &mut s.tm,
            &mut s.glossary,
            &mut s.styleguide,
            &mut s.dictionary,
        ]
        .into_iter()
        .flatten()
        {
            *p = dir.join(&*p);
        }
        Ok(s)
    }
}

/// Host of a URL: `https://h:1/x` -> `h`.
fn host(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |x| x.1);
    let auth = rest.split(['/', '?']).next().unwrap_or(rest);
    let auth = auth.rsplit_once('@').map_or(auth, |x| x.1);
    if let Some(v6) = auth.strip_prefix('[') {
        return v6.split(']').next().unwrap_or(v6).to_string();
    }
    auth.split(':').next().unwrap_or(auth).to_lowercase()
}

/// The title-bar privacy line (architecture 8): "Local only" with no provider or an
/// Ollama on this machine, else "Sends text to: <host>". Mirrors the provider defaults
/// of twofold-mt without opening the keychain.
pub fn privacy(provider: Option<&str>, endpoint: Option<&str>) -> String {
    let Some(spec) = provider else {
        return "Local only".into();
    };
    let kind = spec.split(':').next().unwrap_or(spec);
    let url = match (endpoint, kind) {
        (Some(e), _) => e.to_string(),
        (None, "ollama") => {
            std::env::var("OLLAMA_HOST").unwrap_or_else(|_| "http://localhost:11434".into())
        }
        (None, "openai") => "https://api.openai.com/v1".into(),
        (None, "deepl") if spec.ends_with(":pro") => "https://api.deepl.com".into(),
        (None, "deepl") => "https://api-free.deepl.com".into(),
        (None, _) => return format!("Sends text to: {spec} (unknown provider)"),
    };
    let h = host(&url);
    let local = matches!(h.as_str(), "localhost" | "127.0.0.1" | "::1" | "0.0.0.0");
    if kind == "ollama" && local {
        "Local only".into()
    } else {
        format!("Sends text to: {h}")
    }
}

/// A memory match for the panel; `target` is ready to insert (Ctrl+1..5).
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct TmMatch {
    pub score: u8,
    pub source: String,
    pub target: String,
    /// Word diff from the memory source to this segment's source.
    pub diff: Vec<DiffWord>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct DiffWord {
    /// "same", "added" (in this segment only) or "removed" (in the memory only).
    pub kind: &'static str,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct TermHit {
    pub source: String,
    pub targets: Vec<String>,
    /// The source term itself must not be used.
    pub forbidden: bool,
    /// Target terms that must not be used.
    pub forbidden_targets: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct QaIssue {
    pub code: &'static str,
    /// "blocker" or "warning".
    pub severity: &'static str,
    pub message: String,
    pub suggestion: Option<String>,
}

/// Everything the side panels show for one segment.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct Panels {
    pub matches: Vec<TmMatch>,
    pub terms: Vec<TermHit>,
    pub issues: Vec<QaIssue>,
}

/// How many memory matches the panel shows (Ctrl+1..5).
pub const MATCHES: usize = 5;

/// What a pretranslate run would send, shown before any request.
#[derive(Debug, Clone, PartialEq, serde::Serialize)]
pub struct AgentEstimate {
    pub provider: String,
    /// Text leaves this machine (not a local model).
    pub sends_text_out: bool,
    /// Segments for the provider.
    pub segments: usize,
    pub chars: usize,
    pub tokens: usize,
    /// Segments filled from 100% memory matches, no request.
    pub from_memory: usize,
}

/// A project in the recent list (`recent.json` in the per-user data dir).
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Recent {
    pub path: PathBuf,
    /// "sdlppx", "xliff12", "xliff2", "sdlxliff" or "mqxliff".
    pub format: String,
    /// Segments by state, as of the last open or save.
    pub progress: BTreeMap<String, usize>,
    /// The file is gone (set when listing, not stored).
    #[serde(skip_deserializing)]
    pub missing: bool,
}

/// How many projects the recent list keeps.
pub const RECENT_MAX: usize = 20;

/// Where the recent list lives.
pub fn recent_file() -> Result<PathBuf, String> {
    Ok(twofold_project::data_dir()?.join("recent.json"))
}

/// The recent list, newest first; an absent or unreadable list is empty (it is only a
/// convenience, and the next add rewrites it).
pub fn recent_list(file: &Path) -> Result<Vec<Recent>, String> {
    let text = match std::fs::read_to_string(file) {
        Ok(t) => t,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(format!("{}: {e}", file.display())),
    };
    let mut v: Vec<Recent> = serde_json::from_str(&text).unwrap_or_default();
    for r in &mut v {
        r.missing = !r.path.exists();
    }
    Ok(v)
}

fn recent_write(file: &Path, v: &[Recent]) -> Result<(), String> {
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d).map_err(|e| format!("{}: {e}", d.display()))?;
    }
    let text = serde_json::to_string_pretty(v).map_err(|e| e.to_string())?;
    // Temp file then rename, so a crash never leaves a half-written list.
    let tmp = file.with_extension("json.tmp");
    std::fs::write(&tmp, text).map_err(|e| format!("{}: {e}", tmp.display()))?;
    std::fs::rename(&tmp, file).map_err(|e| format!("{}: {e}", file.display()))
}

/// Puts `entry` first, dropping an older entry for the same path.
pub fn recent_add(file: &Path, entry: Recent) -> Result<Vec<Recent>, String> {
    let mut v = recent_list(file)?;
    v.retain(|r| r.path != entry.path);
    v.insert(0, entry);
    v.truncate(RECENT_MAX);
    recent_write(file, &v)?;
    Ok(v)
}

pub fn recent_remove(file: &Path, path: &Path) -> Result<Vec<Recent>, String> {
    let mut v = recent_list(file)?;
    v.retain(|r| r.path != path);
    recent_write(file, &v)?;
    Ok(v)
}

/// An open file or package being edited by the human.
pub struct Session {
    f: Opened,
    settings: Settings,
    tm: Option<twofold_tm::Tm>,
    ctx: twofold_qa::Ctx,
    dict: Option<spellbook::Dictionary>,
    /// Transactions, newest last, for undo, with the segments each changed.
    undo: Vec<(TxId, Vec<String>)>,
    /// Target and state before an agent draft, for reject.
    before_agent: HashMap<String, (RichText, State)>,
}

impl Session {
    pub fn open(path: &Path) -> Result<Self, String> {
        let f = twofold_project::open(path)?;
        let set = Settings::for_file(path)?;
        let tm = match &set.tm {
            Some(p) if !p.exists() => return Err(format!("{}: no such memory", p.display())),
            Some(p) => {
                Some(twofold_tm::Tm::open(p).map_err(|e| format!("{}: {}", p.display(), e.0))?)
            }
            None => None,
        };
        let terms = match &set.glossary {
            Some(p) => twofold_term::Termbase::load(p).map_err(|e| e.0)?,
            None => Default::default(),
        };
        let ctx = twofold_qa::Ctx {
            src_lang: f.project.src_lang.clone(),
            tgt_lang: f.project.tgt_lang.clone(),
            terms,
        };
        let dict = set
            .dictionary
            .as_deref()
            .map(twofold_qa::load_dictionary)
            .transpose()?;
        Ok(Session {
            f,
            settings: set,
            tm,
            ctx,
            dict,
            undo: Vec::new(),
            before_agent: HashMap::new(),
        })
    }

    /// This project as a recent-list entry.
    pub fn recent(&self) -> Recent {
        let format = if self.f.package {
            "sdlppx".to_string()
        } else {
            self.f
                .project
                .files
                .first()
                .map(|f| format!("{:?}", f.format).to_lowercase())
                .unwrap_or_default()
        };
        let mut progress = BTreeMap::new();
        for r in self.rows() {
            *progress.entry(r.state.to_string()).or_default() += 1;
        }
        Recent {
            path: std::path::absolute(&self.f.path).unwrap_or(self.f.path.clone()),
            format,
            progress,
            missing: false,
        }
    }

    fn segments(&self) -> impl Iterator<Item = &Segment> {
        self.f
            .project
            .files
            .iter()
            .flat_map(|f| &f.units)
            .flat_map(|u| &u.segments)
    }

    /// Memory matches, glossary hits and QA issues for one segment.
    pub fn panels(&self, id: &str) -> Result<Panels, String> {
        let all: Vec<&Segment> = self.segments().collect();
        let i = all
            .iter()
            .position(|s| s.id == id)
            .ok_or(format!("no segment {id}"))?;
        let seg = all[i];
        let near = |j: Option<usize>| {
            j.and_then(|j| all.get(j))
                .map(|s| twofold_qa::text(&s.source))
        };
        let (prev, next) = (near(i.checked_sub(1)), near(Some(i + 1)));
        let (src, tgt) = (&self.ctx.src_lang, &self.ctx.tgt_lang);

        let mut matches = Vec::new();
        if let Some(tm) = &self.tm {
            for c in tm
                .candidates(&seg.source, src, tgt, twofold_tm::CANDIDATES)
                .map_err(|e| e.0)?
            {
                let source = c.entry.source_runs().map_err(|e| e.0)?;
                let ctx = c.entry.same_context(prev.as_deref(), next.as_deref());
                let m = twofold_tm::score(&seg.source, &source, ctx);
                if m.score < twofold_tm::MIN_SCORE {
                    continue;
                }
                let diff = m
                    .diff
                    .into_iter()
                    .map(|d| match d {
                        twofold_tm::Diff::Same(t) => DiffWord {
                            kind: "same",
                            text: t,
                        },
                        twofold_tm::Diff::Added(t) => DiffWord {
                            kind: "added",
                            text: t,
                        },
                        twofold_tm::Diff::Removed(t) => DiffWord {
                            kind: "removed",
                            text: t,
                        },
                    })
                    .collect();
                matches.push(TmMatch {
                    score: m.score,
                    source: to_tag_text(&source),
                    target: to_tag_text(&c.entry.target_runs().map_err(|e| e.0)?),
                    diff,
                });
            }
        }
        matches.sort_by_key(|m| std::cmp::Reverse(m.score));
        matches.truncate(MATCHES);

        let terms = self
            .ctx
            .terms
            .lookup(&twofold_qa::text(&seg.source), src, tgt)
            .into_iter()
            .map(|h| {
                let (bad, ok): (Vec<_>, Vec<_>) = h.targets.into_iter().partition(|t| t.forbidden);
                TermHit {
                    source: h.source,
                    targets: ok.into_iter().map(|t| t.text).collect(),
                    forbidden: h.forbidden,
                    forbidden_targets: bad.into_iter().map(|t| t.text).collect(),
                }
            })
            .collect();

        let issues = self
            .issues()
            .into_iter()
            .filter(|(sid, _)| sid == id)
            .map(|(_, i)| QaIssue {
                code: i.code,
                severity: match i.severity {
                    twofold_qa::Severity::Blocker => "blocker",
                    twofold_qa::Severity::Warning => "warning",
                },
                message: i.message,
                suggestion: i.suggestion,
            })
            .collect();
        Ok(Panels {
            matches,
            terms,
            issues,
        })
    }

    /// Every QA issue in the project, in segment order (cross-segment checks last).
    fn issues(&self) -> Vec<(String, twofold_qa::Issue)> {
        let mut out = Vec::new();
        for s in self.segments() {
            let mut v = twofold_qa::check(&s.source, &s.target, &self.ctx);
            if let Some(&max) = self.f.max_len.get(&s.id) {
                v.extend(twofold_qa::length(&s.target, max));
            }
            if let Some(d) = &self.dict {
                v.extend(twofold_qa::spelling(&s.target, d));
            }
            out.extend(v.into_iter().map(|i| (s.id.clone(), i)));
        }
        let all = self
            .segments()
            .map(|s| (s.id.as_str(), &s.source, &s.target));
        out.extend(
            twofold_qa::inconsistent(all)
                .into_iter()
                .map(|(id, i)| (id.to_string(), i)),
        );
        out
    }

    /// The next segment after `id` (wrapping around) with a QA issue, if any.
    /// Untranslated segments do not count: the editor already walks those.
    pub fn next_issue(&self, id: &str) -> Option<String> {
        let flagged: std::collections::HashSet<String> = self
            .issues()
            .into_iter()
            .filter(|(_, i)| i.code != "untranslated")
            .map(|(s, _)| s)
            .collect();
        let ids: Vec<&str> = self.segments().map(|s| s.id.as_str()).collect();
        let start = ids.iter().position(|s| *s == id).map_or(0, |i| i + 1);
        (0..ids.len())
            .map(|k| ids[(start + k) % ids.len()])
            .find(|s| flagged.contains(*s))
            .map(str::to_string)
    }

    pub fn rows(&self) -> Vec<Row> {
        let mut out = Vec::new();
        for (fi, (_, doc)) in self.f.docs.iter().enumerate() {
            for s in &doc.segments {
                out.push(self.row(&seg_id(self.f.package, fi, &s.id), s.match_pct));
            }
        }
        out
    }

    fn row(&self, id: &str, match_pct: Option<u8>) -> Row {
        let s = self
            .f
            .project
            .segment(id)
            .expect("row of an existing segment");
        Row {
            id: id.to_string(),
            source: to_tag_text(&s.source),
            target: to_tag_text(&s.target),
            state: state_name(s.state),
            match_pct,
            locked: s.locked,
        }
    }

    fn match_pct(&self, id: &str) -> Option<u8> {
        self.f.docs.iter().enumerate().find_map(|(fi, (_, d))| {
            d.segments
                .iter()
                .find(|s| seg_id(self.f.package, fi, &s.id) == id)
                .and_then(|s| s.match_pct)
        })
    }

    /// The human typed `text` (tags as `{id}`) into a segment. `confirm` (Ctrl+Enter)
    /// marks it confirmed; otherwise it is a draft. Returns the updated row.
    pub fn set_target(&mut self, id: &str, text: &str, confirm: bool) -> Result<Row, String> {
        let source = &self
            .f
            .project
            .segment(id)
            .ok_or(format!("no segment {id}"))?
            .source;
        let target = from_tag_text(text, source);
        let state = if confirm {
            State::Confirmed
        } else {
            State::Draft
        };
        let tx = self
            .f
            .project
            .apply(
                Origin::Human,
                vec![Write {
                    segment_id: id.to_string(),
                    target,
                    state,
                }],
            )
            .map_err(|e| format!("{e:?}"))?;
        self.undo.push((tx, vec![id.to_string()]));
        self.learn(&[id.to_string()])?;
        Ok(self.row(id, self.match_pct(id)))
    }

    /// Confirmed segments go to the project memory with their neighbours as context.
    /// Anything not confirmed, locked or empty is skipped; no memory, no-op. Undo leaves
    /// the entry (architecture 4.4).
    fn learn(&mut self, ids: &[String]) -> Result<(), String> {
        let Some(tm) = &mut self.tm else {
            return Ok(());
        };
        let all: Vec<&Segment> = self
            .f
            .project
            .files
            .iter()
            .flat_map(|f| &f.units)
            .flat_map(|u| &u.segments)
            .collect();
        let date = twofold_tm::tmx_now();
        for (i, s) in all.iter().enumerate() {
            if !ids.contains(&s.id)
                || s.state != State::Confirmed
                || s.locked
                || twofold_qa::text(&s.target).trim().is_empty()
            {
                continue;
            }
            let near = |j: Option<usize>| {
                j.and_then(|j| all.get(j))
                    .map(|s| twofold_qa::text(&s.source))
            };
            let e = twofold_tm::Entry {
                src_lang: self.ctx.src_lang.clone(),
                tgt_lang: self.ctx.tgt_lang.clone(),
                source: twofold_tm::seg_xml(&s.source),
                target: twofold_tm::seg_xml(&s.target),
                date: Some(date.clone()),
                context_pre: near(i.checked_sub(1)),
                context_post: near(Some(i + 1)),
                ..Default::default()
            };
            tm.upsert(&e)
                .map_err(|e| format!("confirmed, but the memory was not updated: {}", e.0))?;
        }
        Ok(())
    }

    /// Undo the last edit, accept, reject or agent run; returns the rows it restored
    /// (empty when there is nothing to undo).
    pub fn undo(&mut self) -> Result<Vec<Row>, String> {
        let Some((tx, ids)) = self.undo.pop() else {
            return Ok(Vec::new());
        };
        self.f.project.undo(tx).map_err(|e| format!("{e:?}"))?;
        Ok(self.rows_of(&ids))
    }

    fn rows_of(&self, ids: &[String]) -> Vec<Row> {
        ids.iter()
            .map(|id| self.row(id, self.match_pct(id)))
            .collect()
    }

    /// The privacy line for the title bar.
    pub fn privacy(&self) -> String {
        privacy(
            self.settings.provider.as_deref(),
            self.settings.endpoint.as_deref(),
        )
    }

    /// The provider named in the settings file.
    pub fn provider(&self) -> Result<Box<dyn twofold_mt::Provider>, String> {
        let spec = self.settings.provider.as_deref().ok_or(format!(
            "no provider: add \"provider\": \"ollama:<model>\" to {SETTINGS_FILE}"
        ))?;
        twofold_mt::from_spec(spec, self.settings.endpoint.as_deref()).map_err(|e| e.0)
    }

    fn mt_context<'a>(
        &'a self,
        progress: Option<&'a dyn Fn(usize, usize)>,
    ) -> Result<twofold_mt::job::Context<'a>, String> {
        let style = match &self.settings.styleguide {
            Some(p) => std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))?,
            None => String::new(),
        };
        Ok(twofold_mt::job::Context {
            tm: self.tm.as_ref(),
            terms: self.ctx.terms.clone(),
            style,
            progress,
        })
    }

    /// The cost of a pretranslate run; sends nothing.
    pub fn agent_estimate(
        &self,
        provider: &dyn twofold_mt::Provider,
    ) -> Result<AgentEstimate, String> {
        let cx = self.mt_context(None)?;
        let mut e = AgentEstimate {
            provider: provider.name(),
            sends_text_out: provider.sends_text_out(),
            segments: 0,
            chars: 0,
            tokens: 0,
            from_memory: 0,
        };
        for doc in self.f.current_docs()? {
            twofold_mt::job::pretranslate(&doc, &cx, provider, true, |x, m| {
                e.segments += x.segments;
                e.chars += x.chars;
                e.tokens += x.tokens;
                e.from_memory += m;
            })
            .map_err(|e| e.0)?;
        }
        Ok(e)
    }

    /// Pretranslate untranslated segments (memory, then the provider) as one agent
    /// transaction: every result is a draft. `progress(done, total)` counts segments of
    /// the current file. Returns the rows written.
    pub fn agent_run(
        &mut self,
        provider: &dyn twofold_mt::Provider,
        progress: &dyn Fn(usize, usize),
    ) -> Result<Vec<Row>, String> {
        let cx = self.mt_context(Some(progress))?;
        let mut writes = Vec::new();
        for (fi, doc) in self.f.current_docs()?.iter().enumerate() {
            let out = twofold_mt::job::pretranslate(doc, &cx, provider, false, |_, _| {})
                .map_err(|e| e.0)?;
            let Some(bytes) = out.output else { continue };
            let new = twofold_xliff::Xliff12::parse(bytes).map_err(|e| e.0)?;
            for s in new.segments.iter().filter(|s| out.written.contains(&s.id)) {
                writes.push(Write {
                    segment_id: seg_id(self.f.package, fi, &s.id),
                    target: s.target.clone().unwrap_or_default(),
                    state: State::Draft,
                });
            }
        }
        if writes.is_empty() {
            return Ok(Vec::new());
        }
        let ids: Vec<String> = writes.iter().map(|w| w.segment_id.clone()).collect();
        for id in &ids {
            let s = self.f.project.segment(id).expect("written segment exists");
            self.before_agent
                .insert(id.clone(), (s.target.clone(), s.state));
        }
        let tx = self
            .f
            .project
            .apply(Origin::Agent, writes)
            .map_err(|e| format!("{e:?}"))?;
        self.undo.push((tx, ids.clone()));
        Ok(self.rows_of(&ids))
    }

    /// Agent drafts waiting for the human: draft segments whose last write was an agent's.
    pub fn agent_drafts(&self) -> Vec<Row> {
        self.rows()
            .into_iter()
            .filter(|r| {
                let s = self.f.project.segment(&r.id).expect("row of a segment");
                s.state == State::Draft
                    && s.provenance
                        .last()
                        .is_some_and(|p| p.origin == Origin::Agent)
            })
            .collect()
    }

    /// One human transaction over `ids`; skips ids that are not pending agent drafts.
    fn decide(
        &mut self,
        ids: &[String],
        write: impl Fn(&Self, &str) -> Write,
    ) -> Result<Vec<Row>, String> {
        let pending: Vec<String> = self.agent_drafts().into_iter().map(|r| r.id).collect();
        let ids: Vec<String> = ids
            .iter()
            .filter(|i| pending.contains(i))
            .cloned()
            .collect();
        if ids.is_empty() {
            return Ok(Vec::new());
        }
        let writes = ids.iter().map(|id| write(self, id)).collect();
        let tx = self
            .f
            .project
            .apply(Origin::Human, writes)
            .map_err(|e| format!("{e:?}"))?;
        self.undo.push((tx, ids.clone()));
        Ok(self.rows_of(&ids))
    }

    /// The human accepts agent drafts: confirmed when `confirm`, else kept as human drafts.
    pub fn accept(&mut self, ids: &[String], confirm: bool) -> Result<Vec<Row>, String> {
        let state = if confirm {
            State::Confirmed
        } else {
            State::Draft
        };
        let rows = self.decide(ids, |s, id| Write {
            segment_id: id.to_string(),
            target: s.f.project.segment(id).expect("pending").target.clone(),
            state,
        })?;
        let done: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
        self.learn(&done)?;
        Ok(rows)
    }

    /// The human rejects agent drafts: each gets back its target and state from before.
    pub fn reject(&mut self, ids: &[String]) -> Result<Vec<Row>, String> {
        self.decide(ids, |s, id| {
            let (target, state) = s
                .before_agent
                .get(id)
                .cloned()
                .unwrap_or((Vec::new(), State::New));
            Write {
                segment_id: id.to_string(),
                target,
                state,
            }
        })
    }

    /// Where Save writes: the file itself, or `<name>.sdlrpx` next to a package.
    pub fn save_path(&self) -> PathBuf {
        if !self.f.package {
            return self.f.path.clone();
        }
        let p = self.f.path.with_extension("sdlrpx");
        if p == self.f.path {
            let stem = self
                .f
                .path
                .file_stem()
                .unwrap_or_default()
                .to_string_lossy();
            self.f.path.with_file_name(format!("{stem}-return.sdlrpx"))
        } else {
            p
        }
    }

    /// Save through the lossless writer; the file it replaces is backed up first.
    pub fn save(&self) -> Result<Saved, String> {
        self.f.save(&self.save_path())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corpus(p: &str) -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/synthetic")
            .join(p)
    }

    fn temp_copy(p: &str) -> (PathBuf, PathBuf) {
        let src = corpus(p);
        let dir = std::env::temp_dir().join(format!(
            "twofold-app-{}-{}",
            std::process::id(),
            p.replace(['/', '.'], "-")
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let dst = dir.join(src.file_name().unwrap());
        std::fs::copy(&src, &dst).unwrap();
        (dir, dst)
    }

    #[test]
    fn rows_show_tags_and_close_ids() {
        let s = Session::open(&corpus("xliff12/02-nested-tags.xlf")).unwrap();
        let rows = s.rows();
        assert!(rows.iter().any(|r| r.source.contains("{/")), "{rows:?}");
        assert!(rows.iter().all(|r| !r.source.contains("{/}")));
    }

    #[test]
    fn package_rows_and_match_percent() {
        let s = Session::open(&corpus("pkg/sample.sdlppx")).unwrap();
        let rows = s.rows();
        assert!(rows.iter().all(|r| r.id.contains(':')));
        assert!(rows.iter().any(|r| r.match_pct == Some(100)));
    }

    #[test]
    fn confirm_is_a_human_command_and_undo_restores() {
        let mut s = Session::open(&corpus("xliff12/02-nested-tags.xlf")).unwrap();
        let before = s.rows().into_iter().find(|r| r.id == "3").unwrap();
        let r = s.set_target("3", "Texte {1}avec{/1} tags.", true).unwrap();
        assert_eq!(r.state, "confirmed");
        assert_eq!(s.undo().unwrap(), [before]);
        assert!(s.undo().unwrap().is_empty());
        // Locked segments stay locked for humans too.
        let mut p = Session::open(&corpus("pkg/sample.sdlppx")).unwrap();
        let locked = p.rows().into_iter().find(|r| r.locked).unwrap();
        assert!(p.set_target(&locked.id, "x", true).is_err());
    }

    #[test]
    fn save_changes_only_that_segment() {
        let (dir, path) = temp_copy("xliff12/02-nested-tags.xlf");
        let orig = std::fs::read(&path).unwrap();
        let doc = twofold_xliff::Xliff12::parse(orig.clone()).unwrap();
        let spans = doc
            .segments
            .iter()
            .find(|s| s.id == "3")
            .unwrap()
            .target_spans();
        let (start, end) = (
            spans.iter().map(|r| r.start).min().unwrap(),
            spans.iter().map(|r| r.end).max().unwrap(),
        );
        let mut s = Session::open(&path).unwrap();
        let src = s.rows().into_iter().find(|r| r.id == "3").unwrap().source;
        s.set_target("3", &src, true).unwrap();
        let saved = s.save().unwrap();
        assert_eq!(saved.changed_segments, 1);
        assert!(
            saved.backup.is_some(),
            "the original is backed up before overwrite"
        );
        let out = std::fs::read(&path).unwrap();
        assert_eq!(out[..start], orig[..start]);
        assert_eq!(out[out.len() - (orig.len() - end)..], orig[end..]);
        let back = twofold_xliff::Xliff12::parse(out).unwrap();
        let seg = back.segments.iter().find(|s| s.id == "3").unwrap();
        // XLIFF 1.2 has no "confirmed": it is written as state="translated".
        assert_eq!(seg.state, State::Translated);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn package_save_keeps_unchanged_entries() {
        let (dir, path) = temp_copy("pkg/sample.sdlppx");
        let mut s = Session::open(&path).unwrap();
        let row = s.rows().into_iter().find(|r| r.state == "new").unwrap();
        s.set_target(&row.id, "Neu.", true).unwrap();
        s.save().unwrap();
        let out = s.save_path();
        assert_eq!(out.extension().unwrap(), "sdlrpx");
        let file_no: usize = row.id.split(':').next().unwrap().parse().unwrap();
        let mut a = twofold_pkg::Package::open(&path).unwrap();
        let mut b = twofold_pkg::Package::open(&out).unwrap();
        let changed = a.sdlxliff_names()[file_no - 1].clone();
        for name in a.names() {
            let same = a.read(&name).unwrap() == b.read(&name).unwrap();
            assert_eq!(same, name != changed, "{name}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A project folder with a memory, a glossary and `twofold.json`.
    fn project_with_settings(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("twofold-app-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("doc.xlf");
        std::fs::write(
            &file,
            r#"<?xml version="1.0" encoding="UTF-8"?>
<xliff version="1.2" xmlns="urn:oasis:names:tc:xliff:document:1.2">
 <file original="doc.txt" source-language="en-US" target-language="de-DE" datatype="plaintext">
  <body>
   <trans-unit id="1"><source>Hello world.</source></trans-unit>
   <trans-unit id="2"><source>Price: 1,000.50 EUR &lt;net&gt; today</source></trans-unit>
   <trans-unit id="3"><source>Open the file.</source><target state="translated">Die File öffnen.</target></trans-unit>
   <trans-unit id="4"><source>Wait 5 minutes.</source><target state="translated">Warten Sie 5 Minuten.</target></trans-unit>
  </body>
 </file>
</xliff>"#,
        )
        .unwrap();
        let mut tm = twofold_tm::Tm::open(&dir.join("mem.sqlite")).unwrap();
        let tmx = std::fs::read(corpus("tmx/01-basic.tmx")).unwrap();
        tm.import_tmx(&tmx[..]).unwrap();
        drop(tm);
        std::fs::copy(corpus("term/glossary.csv"), dir.join("terms.csv")).unwrap();
        std::fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"tm": "mem.sqlite", "glossary": "terms.csv"}"#,
        )
        .unwrap();
        (dir, file)
    }

    #[test]
    fn memory_panel_scores_diffs_and_inserts() {
        let (dir, file) = project_with_settings("tm");
        let mut s = Session::open(&file).unwrap();
        let p = s.panels("1").unwrap();
        assert_eq!(p.matches[0].score, 100);
        assert_eq!(p.matches[0].target, "Hallo Welt.");
        assert!(p.matches.len() <= MATCHES);
        let fuzzy = s.panels("2").unwrap().matches;
        assert!(fuzzy[0].score < 100 && fuzzy[0].score >= twofold_tm::MIN_SCORE);
        assert!(
            fuzzy[0]
                .diff
                .iter()
                .any(|d| d.kind == "added" && d.text == "today"),
            "{fuzzy:?}"
        );
        // Ctrl+1 puts the match target into the segment as a human draft.
        let r = s.set_target("1", &p.matches[0].target, false).unwrap();
        assert_eq!((r.target.as_str(), r.state), ("Hallo Welt.", "draft"));
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn glossary_and_qa_panels_and_next_issue() {
        let (dir, file) = project_with_settings("term");
        let s = Session::open(&file).unwrap();
        let p = s.panels("3").unwrap();
        let hits: Vec<_> = p.terms.iter().filter(|h| h.source == "file").collect();
        assert!(hits.iter().any(|h| h.targets == ["Datei"]), "{hits:?}");
        assert!(
            hits.iter().any(|h| h.forbidden_targets == ["File"]),
            "{hits:?}"
        );
        assert!(!p.issues.is_empty(), "forbidden target term is a QA issue");
        assert!(s.panels("4").unwrap().issues.is_empty());
        assert!(s.panels("9").is_err());
        // Next issue skips untranslated segment 1 and wraps around.
        assert_eq!(s.next_issue("3").as_deref(), Some("3"));
        assert_eq!(s.next_issue("1").as_deref(), Some("3"));
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn no_settings_means_empty_panels_and_bad_settings_fail() {
        let s = Session::open(&corpus("xliff12/01-basic.xlf")).unwrap();
        let p = s.panels("1").unwrap();
        assert!(p.matches.is_empty() && p.terms.is_empty());
        let (dir, file) = project_with_settings("bad");
        std::fs::write(dir.join(SETTINGS_FILE), r#"{"tm": "missing.sqlite"}"#).unwrap();
        assert!(Session::open(&file).is_err());
        std::fs::write(dir.join(SETTINGS_FILE), r#"{"tmx": "x"}"#).unwrap();
        assert!(Session::open(&file).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// Answers "DE <source>" and counts requests.
    struct Mock(std::cell::Cell<usize>);

    impl twofold_mt::Provider for Mock {
        fn name(&self) -> String {
            "mock".into()
        }
        fn sends_text_out(&self) -> bool {
            false
        }
        fn translate(&self, _: &str, user: &str) -> Result<String, twofold_mt::Error> {
            self.0.set(self.0.get() + 1);
            Ok(format!("DE {}", user.rsplit("SOURCE: ").next().unwrap()))
        }
    }

    #[test]
    fn agent_run_writes_drafts_only_after_an_estimate() {
        let (dir, file) = project_with_settings("agent");
        let mut s = Session::open(&file).unwrap();
        assert!(s.provider().is_err(), "no provider in the settings");
        let mock = Mock(Default::default());
        let e = s.agent_estimate(&mock).unwrap();
        assert_eq!((e.segments, e.from_memory, mock.0.get()), (1, 1, 0));
        let calls = std::cell::RefCell::new(Vec::new());
        let rows = s
            .agent_run(&mock, &|d, t| calls.borrow_mut().push((d, t)))
            .unwrap();
        assert_eq!(mock.0.get(), 1);
        assert_eq!(calls.borrow().last(), Some(&(2, 2)));
        assert_eq!(rows.len(), 2);
        assert!(rows.iter().all(|r| r.state == "draft"));
        assert_eq!(rows[0].target, "Hallo Welt.");
        assert!(rows[1].target.starts_with("DE Price"));
        assert_eq!(s.agent_drafts(), rows);
        // Translated segments were left alone; a second run has nothing to do.
        assert!(s.agent_run(&mock, &|_, _| {}).unwrap().is_empty());
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn accept_reject_and_undo() {
        let (dir, file) = project_with_settings("decide");
        let mut s = Session::open(&file).unwrap();
        let before = s.rows();
        let mock = Mock(Default::default());
        s.agent_run(&mock, &|_, _| {}).unwrap();
        let ids = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        // Bulk accept confirms only the selected drafts; non-drafts are skipped.
        let r = s.accept(&ids(&["1", "3"]), true).unwrap();
        assert_eq!(r.len(), 1);
        assert_eq!((r[0].id.as_str(), r[0].state), ("1", "confirmed"));
        assert_eq!(s.agent_drafts().len(), 1);
        // Reject restores the target from before the run.
        let r = s.reject(&ids(&["2"])).unwrap();
        assert_eq!(r[0], before[1]);
        assert!(s.agent_drafts().is_empty());
        assert_eq!(s.undo().unwrap()[0].state, "draft");
        assert_eq!(s.agent_drafts().len(), 1);
        assert_eq!(s.undo().unwrap()[0].state, "draft");
        assert_eq!(s.agent_drafts().len(), 2);
        s.undo().unwrap();
        assert_eq!(s.rows(), before);
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn provider_comes_from_settings() {
        let (dir, file) = project_with_settings("provider");
        std::fs::write(
            dir.join(SETTINGS_FILE),
            r#"{"provider": "ollama:m", "endpoint": "http://127.0.0.1:9"}"#,
        )
        .unwrap();
        let s = Session::open(&file).unwrap();
        assert_eq!(s.provider().unwrap().name(), "ollama:m");
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn recent_list_adds_dedupes_removes_and_flags_missing() {
        let (dir, file) = project_with_settings("recent");
        let list = dir.join("data/recent.json");
        assert!(recent_list(&list).unwrap().is_empty());
        std::fs::create_dir_all(list.parent().unwrap()).unwrap();
        std::fs::write(&list, "[{\"path\": ").unwrap();
        assert!(
            recent_list(&list).unwrap().is_empty(),
            "a broken list reads as empty"
        );
        let s = Session::open(&file).unwrap();
        let e = s.recent();
        assert_eq!(e.format, "xliff12");
        assert_eq!(e.progress["new"], 2);
        assert_eq!(e.progress["translated"], 2);
        let pkg = Session::open(&corpus("pkg/sample.sdlppx"))
            .unwrap()
            .recent();
        assert_eq!(pkg.format, "sdlppx");
        recent_add(&list, e.clone()).unwrap();
        recent_add(&list, pkg.clone()).unwrap();
        let v = recent_add(&list, e.clone()).unwrap();
        assert_eq!(v, [e.clone(), pkg.clone()], "deduped, newest first");
        assert_eq!(recent_list(&list).unwrap(), v);
        let v = recent_remove(&list, &pkg.path).unwrap();
        assert_eq!(v, [e]);
        drop(s);
        std::fs::remove_file(&file).unwrap();
        let v = recent_list(&list).unwrap();
        assert!(v[0].missing);
        assert!(Session::open(&v[0].path).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn spelling_issues_reach_the_qa_panel() {
        let (dir, file) = project_with_settings("spell");
        for f in ["tiny.aff", "tiny.dic"] {
            std::fs::copy(corpus(&format!("spell/{f}")), dir.join(f)).unwrap();
        }
        let s = Session::open(&file).unwrap();
        assert!(
            !s.panels("4")
                .unwrap()
                .issues
                .iter()
                .any(|i| i.code == "spelling")
        );
        drop(s);
        std::fs::write(dir.join(SETTINGS_FILE), r#"{"dictionary": "tiny.dic"}"#).unwrap();
        let mut s = Session::open(&file).unwrap();
        s.set_target("4", "Hello wrld.", false).unwrap();
        let p = s.panels("4").unwrap();
        assert!(p.issues.iter().any(|i| i.code == "spelling"), "{p:?}");
        drop(s);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn confirm_teaches_the_memory_once() {
        let (dir, file) = project_with_settings("learn");
        let mem = dir.join("mem.sqlite");
        let count = || {
            let tm = twofold_tm::Tm::open(&mem).unwrap();
            (tm.len().unwrap(), tm.entries().unwrap())
        };
        let (n0, _) = count();
        let mut s = Session::open(&file).unwrap();
        // A draft never reaches the memory.
        s.set_target("3", "Die Datei öffnen.", false).unwrap();
        s.set_target("3", "Die Datei öffnen.", true).unwrap();
        s.set_target("3", "Datei öffnen.", true).unwrap();
        // Agent drafts only after a human accept.
        s.agent_run(&Mock(Default::default()), &|_, _| {}).unwrap();
        drop(s);
        let (n, entries) = count();
        assert_eq!(n, n0 + 1, "re-confirm updates, drafts are not stored");
        let e = entries.last().unwrap();
        assert_eq!(e.target, "Datei öffnen.");
        assert_eq!(
            e.context_pre.as_deref(),
            Some("Price: 1,000.50 EUR <net> today")
        );
        assert_eq!(e.context_post.as_deref(), Some("Wait 5 minutes."));
        let mut s = Session::open(&file).unwrap();
        let m = &s.panels("3").unwrap().matches[0];
        assert_eq!((m.score, m.target.as_str()), (101, "Datei öffnen."));
        s.agent_run(&Mock(Default::default()), &|_, _| {}).unwrap();
        s.accept(&["2".to_string()], true).unwrap();
        drop(s);
        assert_eq!(count().0, n0 + 2);
        // Without a memory in the settings, confirming still works.
        std::fs::write(dir.join(SETTINGS_FILE), "{}").unwrap();
        let mut s = Session::open(&file).unwrap();
        s.set_target("4", "Warten.", true).unwrap();
        drop(s);
        assert_eq!(count().0, n0 + 2);
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn privacy_line_per_provider() {
        let p = |prov, ep| privacy(prov, ep);
        assert_eq!(p(None, None), "Local only");
        assert_eq!(
            p(Some("ollama:m"), Some("http://127.0.0.1:11434")),
            "Local only"
        );
        assert_eq!(
            p(Some("ollama:m"), Some("http://localhost:11434/")),
            "Local only"
        );
        assert_eq!(
            p(Some("ollama:m"), Some("http://gpu-box.lan:11434")),
            "Sends text to: gpu-box.lan"
        );
        assert_eq!(p(Some("openai:gpt"), None), "Sends text to: api.openai.com");
        assert_eq!(
            p(Some("openai:m"), Some("https://openrouter.ai/api/v1")),
            "Sends text to: openrouter.ai"
        );
        // A local OpenAI-compatible server is still reported: only Ollama is assumed local.
        assert_eq!(
            p(Some("openai:m"), Some("http://localhost:8000/v1")),
            "Sends text to: localhost"
        );
        assert_eq!(
            p(Some("deepl:free"), None),
            "Sends text to: api-free.deepl.com"
        );
        assert_eq!(p(Some("deepl:pro"), None), "Sends text to: api.deepl.com");
        let (dir, file) = project_with_settings("privacy");
        assert_eq!(Session::open(&file).unwrap().privacy(), "Local only");
        std::fs::write(dir.join(SETTINGS_FILE), r#"{"provider": "deepl:pro"}"#).unwrap();
        assert_eq!(
            Session::open(&file).unwrap().privacy(),
            "Sends text to: api.deepl.com"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
