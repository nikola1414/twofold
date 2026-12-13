//! One opened file or SDLPPX package as a core `Project`, and saving it back through the
//! lossless writer (an SDLRPX for packages, backup first). Shared by MCP and the app.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

use twofold_core::Project;
use twofold_xliff::{Edit, Xliff12};

pub struct Opened {
    pub path: PathBuf,
    /// An SDLPPX/SDLRPX package: segment ids are `<file number>:<id>`, save writes an SDLRPX.
    pub package: bool,
    /// Each translatable file: its name (package entry or path) and its parsed document.
    pub docs: Vec<(String, Xliff12)>,
    pub project: Project,
    /// Limits from the file, by segment id.
    pub max_len: BTreeMap<String, usize>,
}

/// `TWOFOLD_DATA_DIR`, else the platform's per-user data dir, plus `twofold`.
pub fn data_dir() -> Result<PathBuf, String> {
    if let Some(d) = std::env::var_os("TWOFOLD_DATA_DIR") {
        return Ok(d.into());
    }
    let env = |k| std::env::var_os(k).map(PathBuf::from);
    let base = if cfg!(windows) {
        env("APPDATA")
    } else if cfg!(target_os = "macos") {
        env("HOME").map(|h| h.join("Library/Application Support"))
    } else {
        env("XDG_DATA_HOME").or_else(|| env("HOME").map(|h| h.join(".local/share")))
    };
    Ok(base
        .ok_or("no per-user data dir; set TWOFOLD_DATA_DIR")?
        .join("twofold"))
}

pub fn is_package(path: &Path) -> bool {
    path.extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("sdlppx") || e.eq_ignore_ascii_case("sdlrpx"))
}

pub fn seg_id(package: bool, file: usize, id: &str) -> String {
    if package {
        format!("{}:{id}", file + 1)
    } else {
        id.to_string()
    }
}

pub fn open(path: &Path) -> Result<Opened, String> {
    let shown = path.display();
    let package = is_package(path);
    let mut docs = Vec::new();
    if package {
        let mut pkg = twofold_pkg::Package::open(path).map_err(|e| format!("{shown}: {e}"))?;
        for name in pkg.sdlxliff_names() {
            let bytes = pkg.read(&name).map_err(|e| format!("{name}: {e}"))?;
            docs.push((
                name.clone(),
                Xliff12::parse(bytes).map_err(|e| format!("{name}: {}", e.0))?,
            ));
        }
        if docs.is_empty() {
            return Err(format!("{shown}: no .sdlxliff files in the package"));
        }
    } else {
        let bytes = std::fs::read(path).map_err(|e| format!("{shown}: {e}"))?;
        let name = path.display().to_string();
        docs.push((
            name.clone(),
            Xliff12::parse(bytes).map_err(|e| format!("{name}: {}", e.0))?,
        ));
    }
    let first = &docs[0].1;
    let mut project = Project::default();
    project.src_lang = first.src_lang.clone().unwrap_or_default();
    project.tgt_lang = first.tgt_lang.clone().unwrap_or_default();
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
                twofold_core::Unit {
                    id: id.clone(),
                    segments: vec![twofold_core::Segment {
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
        project.files.push(twofold_core::File {
            path: name.clone(),
            format: doc.format,
            units,
        });
    }
    Ok(Opened {
        path: path.to_path_buf(),
        package,
        docs,
        project,
        max_len,
    })
}

/// What a save did.
#[derive(Debug, Clone, PartialEq)]
pub struct Saved {
    pub changed_segments: usize,
    /// The copy of the file that `dest` replaced, if there was one.
    pub backup: Option<PathBuf>,
}

impl Opened {
    /// Segments of file `fi` that differ from the file as opened; no target and an empty
    /// target are the same.
    fn edits(&self, fi: usize) -> Vec<Edit> {
        self.docs[fi]
            .1
            .segments
            .iter()
            .filter_map(|orig| {
                let s = self.project.segment(&seg_id(self.package, fi, &orig.id))?;
                let before = orig.target.clone().unwrap_or_default();
                (s.target != before || s.state != orig.state).then(|| Edit {
                    id: orig.id.clone(),
                    target: s.target.clone(),
                    state: s.state,
                })
            })
            .collect()
    }

    /// Every file as it would be saved now, parsed again (for jobs that read documents).
    pub fn current_docs(&self) -> Result<Vec<Xliff12>, String> {
        (0..self.docs.len())
            .map(|fi| {
                let bytes = self.docs[fi].1.save(&self.edits(fi)).map_err(|e| e.0)?;
                Xliff12::parse(bytes).map_err(|e| e.0)
            })
            .collect()
    }

    /// Write every segment that differs from the file as opened to `dest`. A package is
    /// written as a return package (only changed entries replaced); `dest` must not be
    /// the source package. A single file may be saved over itself: it is backed up first.
    pub fn save(&self, dest: &Path) -> Result<Saved, String> {
        let mut changed = HashMap::new();
        let mut n = 0;
        for (fi, (name, doc)) in self.docs.iter().enumerate() {
            let edits = self.edits(fi);
            if !edits.is_empty() || !self.package {
                n += edits.len();
                changed.insert(name.clone(), doc.save(&edits).map_err(|e| e.0)?);
            }
        }
        let backup = if self.package {
            twofold_pkg::build_return(&self.path, dest, &changed).map_err(|e| e.to_string())?
        } else {
            let bytes = changed.into_values().next().unwrap_or_default();
            let b = if dest.exists() {
                Some(twofold_pkg::backup(dest).map_err(|e| e.to_string())?)
            } else {
                None
            };
            std::fs::write(dest, bytes).map_err(|e| format!("{}: {e}", dest.display()))?;
            b
        };
        Ok(Saved {
            changed_segments: n,
            backup,
        })
    }
}
