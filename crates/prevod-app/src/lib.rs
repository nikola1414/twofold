//! Commands behind the desktop editor (T-031). Read-only for now.

use std::path::Path;

use prevod_core::{State, to_tag_text};
use prevod_xliff::Xliff12;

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

fn rows(doc: &Xliff12, prefix: Option<usize>) -> Vec<Row> {
    doc.segments
        .iter()
        .map(|s| Row {
            id: prefix.map_or(s.id.clone(), |n| format!("{n}:{}", s.id)),
            source: to_tag_text(&s.source),
            target: s.target.as_ref().map(to_tag_text).unwrap_or_default(),
            state: state_name(s.state),
            match_pct: s.match_pct,
            locked: s.locked,
        })
        .collect()
}

/// Open an XLIFF-family file or an SDLPPX/SDLRPX package and list its segments.
pub fn load_segments(path: &Path) -> Result<Vec<Row>, String> {
    let ext = path
        .extension()
        .map(|e| e.to_string_lossy().to_lowercase())
        .unwrap_or_default();
    let err = |e: String| format!("{}: {e}", path.display());
    if ext == "sdlppx" || ext == "sdlrpx" {
        let mut pkg = prevod_pkg::Package::open(path).map_err(|e| err(e.to_string()))?;
        let mut out = Vec::new();
        for (i, name) in pkg.sdlxliff_names().into_iter().enumerate() {
            let bytes = pkg.read(&name).map_err(|e| err(e.to_string()))?;
            let doc = Xliff12::parse(bytes).map_err(|e| err(format!("{name}: {}", e.0)))?;
            out.extend(rows(&doc, Some(i + 1)));
        }
        return Ok(out);
    }
    let bytes = std::fs::read(path).map_err(|e| err(e.to_string()))?;
    let doc = Xliff12::parse(bytes).map_err(|e| err(e.0))?;
    Ok(rows(&doc, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn corpus(p: &str) -> std::path::PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/synthetic")
            .join(p)
    }

    #[test]
    fn loads_xliff_with_tags_and_states() {
        let rows = load_segments(&corpus("xliff12/02-nested-tags.xlf")).unwrap();
        assert!(!rows.is_empty());
        assert!(rows.iter().any(|r| r.source.contains("{/")), "{rows:?}");
        assert!(
            rows.iter().all(|r| !r.source.contains("{/}")),
            "close tags carry ids"
        );
    }

    #[test]
    fn loads_package_with_file_prefixed_ids_and_match() {
        let rows = load_segments(&corpus("pkg/sample.sdlppx")).unwrap();
        assert!(!rows.is_empty());
        assert!(rows.iter().all(|r| r.id.contains(':')), "{rows:?}");
    }

    #[test]
    fn sdlxliff_match_percent() {
        let dir = corpus("sdlxliff");
        let any = std::fs::read_dir(dir)
            .unwrap()
            .flat_map(|e| load_segments(&e.unwrap().path()).unwrap())
            .any(|r| r.match_pct == Some(100));
        assert!(any);
    }

    #[test]
    fn bad_file_is_an_error() {
        assert!(load_segments(&corpus("does-not-exist.xlf")).is_err());
    }
}
