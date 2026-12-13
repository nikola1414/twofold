//! Phase 3 gate harness (T-030): pretranslate the synthetic corpus plus a synthetic
//! ~2,000-word job, then report the share of agent drafts with zero tag or number QA
//! errors and whether every returned file passes the reimport byte checks.
//!
//! `cargo run --release -p twofold-bench --bin agent-gate -- [--provider mock|ollama:<model>|openai:<model>] [--endpoint <url>] [--report <file.md>]`
//!
//! The default `mock` provider echoes the source with a marker: it proves the harness,
//! not translation quality. A real provider that cannot be reached skips the run.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use twofold_mt::{Error, Provider};
use twofold_xliff::Xliff12;

/// Echoes the SOURCE line of the prompt with a `[mt]` marker; tags and numbers kept.
struct Mock;

impl Provider for Mock {
    fn name(&self) -> String {
        "mock".into()
    }
    fn sends_text_out(&self) -> bool {
        false
    }
    fn translate(&self, _system: &str, user: &str) -> Result<String, Error> {
        let src = user.rsplit("SOURCE: ").next().unwrap_or_default();
        Ok(format!("[mt] {src}"))
    }
}

#[derive(Debug, Default, Clone, PartialEq)]
struct Row {
    file: String,
    drafted: usize,
    /// Drafts with no tag-* or number-* QA issue.
    clean: usize,
    reimport_ok: bool,
    note: String,
}

/// xorshift64*, fixed seed: the generated job is the same on every run.
struct Rng(u64);

impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        (self.0.wrapping_mul(0x2545_F491_4F6C_DD1D) % n as u64) as usize
    }
}

/// An XLIFF 1.2 job of about 2,000 source words, with paired and standalone tags and
/// numbers in some segments, all untranslated.
fn job_2000() -> Vec<u8> {
    const W: [&str; 24] = [
        "open", "the", "settings", "file", "and", "select", "printer", "network", "before",
        "saving", "your", "report", "click", "button", "on", "screen", "to", "update", "list",
        "of", "users", "with", "new", "password",
    ];
    let mut rng = Rng(0x2026_1207);
    let mut x = String::from(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<xliff version=\"1.2\" xmlns=\"urn:oasis:names:tc:xliff:document:1.2\">\n <file original=\"job.txt\" source-language=\"en-US\" target-language=\"de-DE\" datatype=\"plaintext\">\n  <body>\n",
    );
    let mut words = 0;
    let mut id = 0;
    while words < 2000 {
        id += 1;
        let n = 6 + rng.below(14);
        let mut s: Vec<String> = (0..n).map(|_| W[rng.below(W.len())].to_string()).collect();
        match rng.below(4) {
            0 => {
                let i = rng.below(n);
                s[i] = format!("<g id=\"{id}a\">{}</g>", s[i]);
            }
            1 => s.insert(rng.below(n), format!("<x id=\"{id}b\"/>")),
            2 => s.insert(rng.below(n), (rng.below(5000) + 1).to_string()),
            _ => {}
        }
        words += n;
        let mut text = s.join(" ");
        text[..1].make_ascii_uppercase();
        x += &format!(
            "   <trans-unit id=\"{id}\">\n    <source>{text}.</source>\n   </trans-unit>\n"
        );
    }
    x += "  </body>\n </file>\n</xliff>\n";
    x.into_bytes()
}

/// Reimport checks for one returned file: it parses, untouched segments are unchanged,
/// written ones are drafts, and every byte outside the written segments' target spans is
/// kept, in order (architecture 7.2).
fn reimport_ok(orig: &Xliff12, out: &[u8], written: &[String]) -> Result<(), String> {
    let back = Xliff12::parse(out.to_vec()).map_err(|e| format!("does not parse: {}", e.0))?;
    if back.segments.len() != orig.segments.len() {
        return Err("segment count changed".into());
    }
    for (a, b) in orig.segments.iter().zip(&back.segments) {
        if written.contains(&a.id) {
            if b.state != twofold_core::State::Draft {
                return Err(format!("segment {} is {:?}, not Draft", a.id, b.state));
            }
        } else if a.target != b.target || a.state != b.state {
            return Err(format!("untouched segment {} changed", a.id));
        }
    }
    let mut spans: Vec<_> = orig
        .segments
        .iter()
        .filter(|s| written.contains(&s.id))
        .flat_map(|s| s.target_spans())
        .collect();
    spans.sort_by_key(|r| r.start);
    let bytes = orig.original();
    let (mut at, mut pos) = (0, 0);
    for r in spans
        .iter()
        .chain(std::iter::once(&(bytes.len()..bytes.len())))
    {
        let kept = &bytes[at.min(r.start)..r.start];
        match out[pos..]
            .windows(kept.len().max(1))
            .position(|w| kept.is_empty() || w == kept)
        {
            Some(p) => pos += p + kept.len(),
            None => return Err(format!("original bytes {}..{} not kept", at, r.start)),
        }
        at = at.max(r.end);
    }
    Ok(())
}

fn run_doc(name: &str, bytes: Vec<u8>, p: &dyn Provider) -> Result<(Row, Option<Vec<u8>>), Error> {
    let doc = Xliff12::parse(bytes).map_err(|e| Error(format!("{name}: {}", e.0)))?;
    let cx = twofold_mt::job::Context::default();
    let out = twofold_mt::job::pretranslate(&doc, &cx, p, false, |_, _| {})?;
    let bytes = out.output.unwrap_or_default();
    let back = Xliff12::parse(bytes.clone()).ok();
    let ctx = twofold_qa::Ctx {
        src_lang: doc.src_lang.clone().unwrap_or_default(),
        tgt_lang: doc.tgt_lang.clone().unwrap_or_default(),
        ..Default::default()
    };
    let clean = back.as_ref().map_or(0, |b| {
        b.segments
            .iter()
            .filter(|s| out.written.contains(&s.id))
            .filter(|s| {
                let t = s.target.clone().unwrap_or_default();
                !twofold_qa::check(&s.source, &t, &ctx)
                    .iter()
                    .any(|i| i.code.starts_with("tag-") || i.code.starts_with("number-"))
            })
            .count()
    });
    let check = reimport_ok(&doc, &bytes, &out.written);
    let row = Row {
        file: name.into(),
        drafted: out.written.len(),
        clean,
        reimport_ok: check.is_ok(),
        note: check.err().unwrap_or_default(),
    };
    let changed = (!out.written.is_empty()).then_some(bytes);
    Ok((row, changed))
}

fn gate(root: &Path, p: &dyn Provider) -> Result<Vec<Row>, Error> {
    let mut rows = Vec::new();
    for dir in ["xliff12", "xliff2", "sdlxliff", "mqxliff"] {
        let mut files: Vec<PathBuf> = std::fs::read_dir(root.join("corpus/synthetic").join(dir))?
            .map(|e| e.map(|e| e.path()))
            .collect::<Result<_, _>>()?;
        files.sort();
        for f in files {
            let name = format!("{dir}/{}", f.file_name().unwrap().to_string_lossy());
            rows.push(run_doc(&name, std::fs::read(&f)?, p)?.0);
        }
    }
    rows.push(run_doc("generated/job-2000-words.xlf", job_2000(), p)?.0);

    // The SDLPPX: every .sdlxliff pretranslated, the SDLRPX rebuilt; unchanged entries
    // must stay byte-identical.
    let src = root.join("corpus/synthetic/pkg/sample.sdlppx");
    let mut pkg = twofold_pkg::Package::open(&src).map_err(|e| Error(e.to_string()))?;
    let mut changed = HashMap::new();
    let mut row = Row {
        file: "pkg/sample.sdlppx -> .sdlrpx".into(),
        reimport_ok: true,
        ..Row::default()
    };
    for name in pkg.sdlxliff_names() {
        let bytes = pkg.read(&name).map_err(|e| Error(e.to_string()))?;
        let (r, out) = run_doc(&name, bytes, p)?;
        row.drafted += r.drafted;
        row.clean += r.clean;
        if !r.reimport_ok {
            row.reimport_ok = false;
            row.note = format!("{name}: {}", r.note);
        }
        if let Some(out) = out {
            changed.insert(name, out);
        }
    }
    let rpx =
        twofold_pkg::rebuild(&std::fs::read(&src)?, &changed).map_err(|e| Error(e.to_string()))?;
    let tmp = std::env::temp_dir().join(format!("agent-gate-{}.sdlrpx", std::process::id()));
    std::fs::write(&tmp, rpx)?;
    let mut back = twofold_pkg::Package::open(&tmp).map_err(|e| Error(e.to_string()))?;
    for name in pkg.names() {
        if changed.contains_key(&name) {
            continue;
        }
        let a = pkg.read(&name).map_err(|e| Error(e.to_string()))?;
        let b = back.read(&name).map_err(|e| Error(e.to_string()))?;
        if a != b {
            row.reimport_ok = false;
            row.note = format!("unchanged entry {name} differs");
        }
    }
    let _ = std::fs::remove_file(&tmp);
    rows.push(row);
    Ok(rows)
}

fn report(provider: &str, rows: &[Row]) -> String {
    let drafted: usize = rows.iter().map(|r| r.drafted).sum();
    let clean: usize = rows.iter().map(|r| r.clean).sum();
    let all_ok = rows.iter().all(|r| r.reimport_ok);
    let share = if drafted == 0 {
        0.0
    } else {
        100.0 * clean as f64 / drafted as f64
    };
    let mut s = format!(
        "Provider: `{provider}`\n\n- Agent-drafted segments: {drafted}\n- With zero tag or number QA errors: {clean} ({share:.1}%)\n- Reimport byte checks: {}\n\n| File | Drafted | Clean (tags, numbers) | Reimport | Note |\n|---|---|---|---|---|\n",
        if all_ok { "all clean" } else { "FAILED" }
    );
    for r in rows {
        s += &format!(
            "| {} | {} | {} | {} | {} |\n",
            r.file,
            r.drafted,
            r.clean,
            if r.reimport_ok { "ok" } else { "FAILED" },
            r.note
        );
    }
    s
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let flag = |n: &str| args.windows(2).find(|w| w[0] == n).map(|w| w[1].clone());
    let spec = flag("--provider").unwrap_or_else(|| "mock".into());
    let provider: Box<dyn Provider> = if spec == "mock" {
        Box::new(Mock)
    } else {
        match twofold_mt::from_spec(&spec, flag("--endpoint").as_deref()) {
            Ok(p) => p,
            Err(e) => {
                eprintln!("agent-gate: {}", e.0);
                std::process::exit(2);
            }
        }
    };
    // A real provider that is not running skips the run instead of failing it.
    if spec != "mock"
        && let Err(e) = provider.translate("Reply with OK.", "SOURCE: OK")
    {
        println!(
            "skipped: provider {spec} not reachable ({}); the mock run covers the harness",
            e.0
        );
        return;
    }
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
    let rows = match gate(&root, provider.as_ref()) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("agent-gate: {}", e.0);
            std::process::exit(1);
        }
    };
    let text = report(&spec, &rows);
    println!("{text}");
    if let Some(path) = flag("--report") {
        std::fs::write(&path, format!("# Agent gate (T-030)\n\n{text}")).expect("write report");
    }
    if !rows.iter().all(|r| r.reimport_ok) {
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs in CI (`cargo test --all`): the whole harness with the mock provider.
    #[test]
    fn gate_with_mock_provider() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("..");
        let rows = gate(&root, &Mock).unwrap();
        for r in &rows {
            assert!(r.reimport_ok, "{}: {}", r.file, r.note);
        }
        let job = rows
            .iter()
            .find(|r| r.file.starts_with("generated/"))
            .unwrap();
        assert!(job.drafted > 100, "{job:?}");
        // The echo keeps every tag, so tag errors are impossible; only locale number
        // formats may differ.
        assert!(rows.iter().map(|r| r.drafted).sum::<usize>() > 0);
        let text = report("mock", &rows);
        assert!(text.contains("Reimport byte checks: all clean"), "{text}");
    }

    #[test]
    fn job_has_about_2000_words() {
        let doc = Xliff12::parse(job_2000()).unwrap();
        let words: usize = doc
            .segments
            .iter()
            .map(|s| twofold_qa::text(&s.source).split_whitespace().count())
            .sum();
        assert!((2000..2200).contains(&words), "{words}");
    }
}
