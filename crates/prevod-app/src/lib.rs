//! Commands behind the desktop editor. All logic lives here; the UI only calls these.

use std::path::{Path, PathBuf};

use prevod_core::{Origin, State, TxId, Write, from_tag_text, to_tag_text};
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

/// An open file or package being edited by the human.
pub struct Session {
    f: Opened,
    /// Human transactions, newest last, for undo.
    undo: Vec<(TxId, String)>,
}

impl Session {
    pub fn open(path: &Path) -> Result<Self, String> {
        Ok(Session {
            f: prevod_project::open(path)?,
            undo: Vec::new(),
        })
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
}
