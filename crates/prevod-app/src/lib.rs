//! Commands behind the desktop editor. All logic lives here; the UI only calls these.

use std::path::{Path, PathBuf};

use prevod_core::{Origin, Segment, State, TxId, Write, from_tag_text, to_tag_text};
use prevod_project::{Opened, Saved, seg_id};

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

/// `prevod.json` in the opened file's folder. Relative paths are from that folder.
#[derive(Debug, Default, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Settings {
    /// Translation memory (.sqlite, as written by `prevod tm import`).
    pub tm: Option<PathBuf>,
    /// Glossary (.tbx or .csv).
    pub glossary: Option<PathBuf>,
}

pub const SETTINGS_FILE: &str = "prevod.json";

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
        for p in [&mut s.tm, &mut s.glossary].into_iter().flatten() {
            *p = dir.join(&*p);
        }
        Ok(s)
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

/// An open file or package being edited by the human.
pub struct Session {
    f: Opened,
    tm: Option<prevod_tm::Tm>,
    ctx: prevod_qa::Ctx,
    /// Human transactions, newest last, for undo.
    undo: Vec<(TxId, String)>,
}

impl Session {
    pub fn open(path: &Path) -> Result<Self, String> {
        let f = prevod_project::open(path)?;
        let set = Settings::for_file(path)?;
        let tm = match &set.tm {
            Some(p) if !p.exists() => return Err(format!("{}: no such memory", p.display())),
            Some(p) => {
                Some(prevod_tm::Tm::open(p).map_err(|e| format!("{}: {}", p.display(), e.0))?)
            }
            None => None,
        };
        let terms = match &set.glossary {
            Some(p) => prevod_term::Termbase::load(p).map_err(|e| e.0)?,
            None => Default::default(),
        };
        let ctx = prevod_qa::Ctx {
            src_lang: f.project.src_lang.clone(),
            tgt_lang: f.project.tgt_lang.clone(),
            terms,
        };
        Ok(Session {
            f,
            tm,
            ctx,
            undo: Vec::new(),
        })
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
                .map(|s| prevod_qa::text(&s.source))
        };
        let (prev, next) = (near(i.checked_sub(1)), near(Some(i + 1)));
        let (src, tgt) = (&self.ctx.src_lang, &self.ctx.tgt_lang);

        let mut matches = Vec::new();
        if let Some(tm) = &self.tm {
            for c in tm
                .candidates(&seg.source, src, tgt, prevod_tm::CANDIDATES)
                .map_err(|e| e.0)?
            {
                let source = c.entry.source_runs().map_err(|e| e.0)?;
                let ctx = c.entry.same_context(prev.as_deref(), next.as_deref());
                let m = prevod_tm::score(&seg.source, &source, ctx);
                if m.score < prevod_tm::MIN_SCORE {
                    continue;
                }
                let diff = m
                    .diff
                    .into_iter()
                    .map(|d| match d {
                        prevod_tm::Diff::Same(t) => DiffWord {
                            kind: "same",
                            text: t,
                        },
                        prevod_tm::Diff::Added(t) => DiffWord {
                            kind: "added",
                            text: t,
                        },
                        prevod_tm::Diff::Removed(t) => DiffWord {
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
            .lookup(&prevod_qa::text(&seg.source), src, tgt)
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
                    prevod_qa::Severity::Blocker => "blocker",
                    prevod_qa::Severity::Warning => "warning",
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
    fn issues(&self) -> Vec<(String, prevod_qa::Issue)> {
        let mut out = Vec::new();
        for s in self.segments() {
            let mut v = prevod_qa::check(&s.source, &s.target, &self.ctx);
            if let Some(&max) = self.f.max_len.get(&s.id) {
                v.extend(prevod_qa::length(&s.target, max));
            }
            out.extend(v.into_iter().map(|i| (s.id.clone(), i)));
        }
        let all = self
            .segments()
            .map(|s| (s.id.as_str(), &s.source, &s.target));
        out.extend(
            prevod_qa::inconsistent(all)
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
        self.undo.push((tx, id.to_string()));
        Ok(self.row(id, self.match_pct(id)))
    }

    /// Undo the last edit; returns the row it restored, or None when there is nothing to undo.
    pub fn undo(&mut self) -> Result<Option<Row>, String> {
        let Some((tx, id)) = self.undo.pop() else {
            return Ok(None);
        };
        self.f.project.undo(tx).map_err(|e| format!("{e:?}"))?;
        Ok(Some(self.row(&id, self.match_pct(&id))))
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
            "prevod-app-{}-{}",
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
        let r = s.undo().unwrap().unwrap();
        assert_eq!(r, before);
        assert_eq!(s.undo().unwrap(), None);
        // Locked segments stay locked for humans too.
        let mut p = Session::open(&corpus("pkg/sample.sdlppx")).unwrap();
        let locked = p.rows().into_iter().find(|r| r.locked).unwrap();
        assert!(p.set_target(&locked.id, "x", true).is_err());
    }

    #[test]
    fn save_changes_only_that_segment() {
        let (dir, path) = temp_copy("xliff12/02-nested-tags.xlf");
        let orig = std::fs::read(&path).unwrap();
        let doc = prevod_xliff::Xliff12::parse(orig.clone()).unwrap();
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
        let back = prevod_xliff::Xliff12::parse(out).unwrap();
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
        let mut a = prevod_pkg::Package::open(&path).unwrap();
        let mut b = prevod_pkg::Package::open(&out).unwrap();
        let changed = a.sdlxliff_names()[file_no - 1].clone();
        for name in a.names() {
            let same = a.read(&name).unwrap() == b.read(&name).unwrap();
            assert_eq!(same, name != changed, "{name}");
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// A project folder with a memory, a glossary and `prevod.json`.
    fn project_with_settings(name: &str) -> (PathBuf, PathBuf) {
        let dir = std::env::temp_dir().join(format!("prevod-app-{}-{name}", std::process::id()));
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
        let mut tm = prevod_tm::Tm::open(&dir.join("mem.sqlite")).unwrap();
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
        assert!(fuzzy[0].score < 100 && fuzzy[0].score >= prevod_tm::MIN_SCORE);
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
}
