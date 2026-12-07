//! `prevod pretranslate`: memory and MT drafts for untranslated segments. The work is
//! `prevod_mt::job::pretranslate`; this reads the inputs, prints the estimate before any
//! request, and writes `--out` (never the source; an existing file is backed up).

use prevod_xliff::Xliff12;

pub const USAGE: &str = "       prevod pretranslate <file> --provider <ollama:model|openai:model> --out <file> [--endpoint <url>] [--tm <tm>] [--term <glossary>] [--styleguide <notes.md>] [--dry-run]";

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

pub fn run(a: Args) -> Result<String, String> {
    let provider = prevod_mt::from_spec(a.provider, a.endpoint).map_err(|e| e.0)?;
    let out = match (a.out, a.dry_run) {
        (Some(o), _) => Some(o),
        (None, true) => None,
        (None, false) => {
            return Err("--out <file> is required (the source file is never overwritten)".into());
        }
    };
    let doc = Xliff12::parse(std::fs::read(a.file).map_err(|e| format!("{}: {e}", a.file))?)
        .map_err(|e| format!("{}: {}", a.file, e.0))?;
    let tm = a.tm.map(crate::tm::open_existing).transpose()?;
    let cx = prevod_mt::job::Context {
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
    };
    let name = provider.name();
    let out_of_machine = provider.sends_text_out();
    let r = prevod_mt::job::pretranslate(&doc, &cx, provider.as_ref(), a.dry_run, |est, from_memory| {
        eprintln!(
            "estimate: {} segment(s) to {name} ({}), about {} characters / {} tokens; {from_memory} from memory (100%)",
            est.segments,
            if out_of_machine { "sends text out of this machine" } else { "local only" },
            est.chars,
            est.tokens,
        );
    })
    .map_err(|e| e.0)?;
    let (Some(bytes), Some(out)) = (r.output, out) else {
        return Ok("dry run: nothing sent, nothing written".into());
    };
    let dest = std::path::Path::new(out);
    if dest.exists() {
        prevod_pkg::backup(dest).map_err(|e| e.to_string())?;
    }
    std::fs::write(dest, bytes).map_err(|e| format!("{out}: {e}"))?;
    Ok(format!(
        "{out}: {} draft(s) written ({} from memory, {} by {name}); {} QA blocker(s), run prevod qa",
        r.written.len(),
        r.from_memory,
        r.written.len() - r.from_memory,
        r.blockers
    ))
}
