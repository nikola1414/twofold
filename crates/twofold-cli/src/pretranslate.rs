//! `twofold pretranslate`: memory and MT drafts for untranslated segments. The work is
//! `twofold_mt::job::pretranslate`; this reads the inputs, prints the estimate for the
//! whole job before any request, and writes `--out` (never the source; an existing file
//! is backed up). An SDLPPX package is written as an SDLRPX: only changed files replaced.

use std::collections::HashMap;
use std::path::Path;

use twofold_mt::Estimate;
use twofold_xliff::Xliff12;

pub const USAGE: &str = "       twofold pretranslate <file|package.sdlppx> --provider <ollama:model|openai:model> --out <file|return.sdlrpx> [--endpoint <url>] [--tm <tm>] [--term <glossary>] [--styleguide <notes.md>] [--dry-run]";

pub struct Args<'a> {
    pub file: &'a str,
    pub provider: &'a str,
    pub out: Option<&'a str>,
    pub endpoint: Option<&'a str>,
    pub tm: Option<&'a str>,
    pub term: Option<&'a str>,
    pub style: Option<&'a str>,
    pub dry_run: bool,
}

fn is_package(p: &str) -> bool {
    Path::new(p)
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case("sdlppx") || e.eq_ignore_ascii_case("sdlrpx"))
}

pub fn run(a: Args) -> Result<String, String> {
    let provider = twofold_mt::from_spec(a.provider, a.endpoint).map_err(|e| e.0)?;
    let out = match (a.out, a.dry_run) {
        (Some(o), _) => Some(o),
        (None, true) => None,
        (None, false) => {
            return Err("--out <file> is required (the source file is never overwritten)".into());
        }
    };
    let package = is_package(a.file);
    // (name inside the package, or the file path; parsed document)
    let mut docs: Vec<(String, Xliff12)> = Vec::new();
    if package {
        let mut pkg = twofold_pkg::Package::open(Path::new(a.file))
            .map_err(|e| format!("{}: {e}", a.file))?;
        for name in pkg.sdlxliff_names() {
            let bytes = pkg.read(&name).map_err(|e| format!("{name}: {e}"))?;
            docs.push((
                name.clone(),
                Xliff12::parse(bytes).map_err(|e| format!("{name}: {}", e.0))?,
            ));
        }
    } else {
        let bytes = std::fs::read(a.file).map_err(|e| format!("{}: {e}", a.file))?;
        docs.push((
            a.file.to_string(),
            Xliff12::parse(bytes).map_err(|e| format!("{}: {}", a.file, e.0))?,
        ));
    }
    let tm = a.tm.map(crate::tm::open_existing).transpose()?;
    let cx = twofold_mt::job::Context {
        tm: tm.as_ref(),
        terms: a
            .term
            .map(crate::load_terms)
            .transpose()?
            .unwrap_or_default(),
        style: a
            .style
            .map(|p| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}")))
            .transpose()?
            .unwrap_or_default(),
        progress: None,
    };
    let name = provider.name();

    // Cost guard: plan every file (no requests), print the total, then translate.
    let (mut total, mut from_memory) = (Estimate::default(), 0);
    for (_, doc) in &docs {
        twofold_mt::job::pretranslate(doc, &cx, provider.as_ref(), true, |e, m| {
            total.segments += e.segments;
            total.chars += e.chars;
            total.tokens += e.tokens;
            from_memory += m;
        })
        .map_err(|e| e.0)?;
    }
    eprintln!(
        "estimate: {} segment(s) to {name} ({}), about {} characters / {} tokens; {from_memory} from memory (100%)",
        total.segments,
        if provider.sends_text_out() {
            "sends text out of this machine"
        } else {
            "local only"
        },
        total.chars,
        total.tokens,
    );
    let Some(out) = out.filter(|_| !a.dry_run) else {
        return Ok("dry run: nothing sent, nothing written".into());
    };

    let (mut written, mut blockers, mut skipped) = (0, 0, 0);
    let mut changed = HashMap::new();
    for (doc_name, doc) in &docs {
        let r = twofold_mt::job::pretranslate(doc, &cx, provider.as_ref(), false, |_, _| {})
            .map_err(|e| format!("{doc_name}: {}", e.0))?;
        written += r.written.len();
        blockers += r.blockers;
        skipped += r.skipped.len();
        if let Some(bytes) = r.output.filter(|_| !r.written.is_empty() || !package) {
            changed.insert(doc_name.clone(), bytes);
        }
    }
    let dest = Path::new(out);
    if package {
        twofold_pkg::build_return(Path::new(a.file), dest, &changed).map_err(|e| e.to_string())?;
    } else {
        if dest.exists() {
            twofold_pkg::backup(dest).map_err(|e| e.to_string())?;
        }
        let bytes = changed.into_values().next().unwrap_or_default();
        std::fs::write(dest, bytes).map_err(|e| format!("{out}: {e}"))?;
    }
    Ok(format!(
        "{out}: {written} draft(s) written ({from_memory} from memory, {} by {name}); {skipped} left untranslated (reply broke the inline tags); {blockers} QA blocker(s), run twofold qa",
        written - from_memory
    ))
}
