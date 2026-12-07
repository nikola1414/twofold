//! `prevod` command line.

use std::process::ExitCode;

use prevod_core::{Run, State};
use prevod_xliff::Xliff12;
use unicode_segmentation::UnicodeSegmentation;

mod pretranslate;
mod tm;

const USAGE: &str = "usage: prevod inspect <file> [--json]\n       prevod qa <file> [--term <glossary.tbx|.csv>] [--dict <hunspell.dic>] [--json]\n       prevod mcp [--tm <tm>] [--term <glossary>] [--styleguide <notes.md>]
       prevod mt set-key   (reads the API key from stdin, stores it in the OS keychain)";

fn usage() -> ExitCode {
    eprintln!("{USAGE}\n{}\n{}", tm::USAGE, pretranslate::USAGE);
    ExitCode::from(2)
}

/// Exit codes: 0 ok, 1 error or QA blockers found, 2 usage.
fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let json = args.iter().any(|a| a == "--json");
    let rest: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--json")
        .collect();
    let (path, result) = match rest.as_slice() {
        ["inspect", path] => (path, inspect(path, json).map(|o| (o, false))),
        ["qa", opts @ ..] => {
            // One file plus optional `--term <file>` and `--dict <file>`, any order.
            let flag = |n: &str| opts.windows(2).find(|w| w[0] == n).map(|w| w[1]);
            let mut skip = false;
            let files: Vec<&&str> = opts
                .iter()
                .filter(|a| {
                    let s = skip;
                    skip = **a == "--term" || **a == "--dict";
                    !s && !skip
                })
                .collect();
            let [path] = files.as_slice() else {
                return usage();
            };
            (*path, qa(path, flag("--term"), flag("--dict"), json))
        }
        ["pretranslate", file, opts @ ..] => {
            let flag = |n: &str| opts.windows(2).find(|w| w[0] == n).map(|w| w[1]);
            let Some(provider) = flag("--provider") else {
                return usage();
            };
            if flag("--out").is_some_and(|o| o == *file) {
                eprintln!("prevod: --out must not be the source file");
                return ExitCode::from(2);
            }
            let args = pretranslate::Args {
                file,
                provider,
                out: flag("--out"),
                endpoint: flag("--endpoint"),
                tm: flag("--tm"),
                term: flag("--term"),
                style: flag("--styleguide"),
                dry_run: opts.contains(&"--dry-run"),
            };
            (file, pretranslate::run(args).map(|o| (o, false)))
        }
        ["mt", "set-key"] => {
            // From stdin, never argv: a key on the command line lands in shell history.
            let mut key = String::new();
            if let Err(e) = std::io::stdin().read_line(&mut key) {
                eprintln!("prevod: {e}");
                return ExitCode::from(1);
            }
            let key = key.trim();
            if key.is_empty() {
                eprintln!("prevod: no key on stdin");
                return ExitCode::from(2);
            }
            return match prevod_mt::key::KeyStore::set(&prevod_mt::key::OsKeyStore, key) {
                Ok(()) => {
                    println!(
                        "API key stored in the OS keychain ({} overrides it)",
                        prevod_mt::key::ENV
                    );
                    ExitCode::SUCCESS
                }
                Err(e) => {
                    eprintln!("prevod: {}", e.0);
                    ExitCode::from(1)
                }
            };
        }
        ["mcp", opts @ ..] => {
            let flag = |n: &str| opts.windows(2).find(|w| w[0] == n).map(|w| w[1]);
            return match mcp(flag("--tm"), flag("--term"), flag("--styleguide")) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => {
                    eprintln!("prevod mcp: {e}");
                    ExitCode::FAILURE
                }
            };
        }
        ["tm", sub @ ..] => match tm::run(sub, json) {
            Err(None) => return usage(),
            r => (
                &"tm",
                r.map(|o| (o, false)).map_err(Option::unwrap_or_default),
            ),
        },
        _ => return usage(),
    };
    match result {
        Ok((out, blockers)) => {
            println!("{out}");
            if blockers {
                ExitCode::FAILURE
            } else {
                ExitCode::SUCCESS
            }
        }
        Err(e) => {
            eprintln!("prevod: {path}: {e}");
            ExitCode::FAILURE
        }
    }
}

fn load(path: &str) -> Result<Xliff12, String> {
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    Xliff12::parse(bytes).map_err(|e| e.0)
}

/// MCP server on stdio until the client disconnects.
fn mcp(tm: Option<&str>, term: Option<&str>, style: Option<&str>) -> Result<(), String> {
    let cfg = prevod_mcp::Config {
        tm: tm.map(tm::open_existing).transpose()?,
        terms: term.map(load_terms).transpose()?.unwrap_or_default(),
        styleguide: style
            .map(|p| std::fs::read_to_string(p).map_err(|e| format!("{p}: {e}")))
            .transpose()?
            .unwrap_or_default(),
    };
    prevod_mcp::serve(cfg)
}

/// A glossary file: `.csv` by extension, else TBX.
fn load_terms(path: &str) -> Result<prevod_term::Termbase, String> {
    let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
    let tb = if path.to_ascii_lowercase().ends_with(".csv") {
        let text = String::from_utf8(bytes).map_err(|e| format!("{path}: {e}"))?;
        prevod_term::Termbase::from_csv(&text)
    } else {
        prevod_term::Termbase::from_tbx(&bytes)
    };
    tb.map_err(|e| format!("{path}: {}", e.0))
}

/// Run QA on every segment. Returns the report and whether any blocker was found.
fn qa(
    path: &str,
    term: Option<&str>,
    dict: Option<&str>,
    json: bool,
) -> Result<(String, bool), String> {
    let terms = term.map(load_terms).transpose()?.unwrap_or_default();
    // Hunspell pair: `x.dic` with `x.aff` next to it.
    let dict = dict
        .map(|d| {
            let aff = std::path::Path::new(d).with_extension("aff");
            let read = |p: &std::path::Path| {
                std::fs::read_to_string(p).map_err(|e| format!("{}: {e}", p.display()))
            };
            spellbook::Dictionary::new(&read(&aff)?, &read(d.as_ref())?)
                .map_err(|e| format!("{d}: {e}"))
        })
        .transpose()?;
    let doc = load(path)?;
    let ctx = prevod_qa::Ctx {
        src_lang: doc.src_lang.clone().unwrap_or_default(),
        tgt_lang: doc.tgt_lang.clone().unwrap_or_default(),
        terms,
    };
    let none = Vec::new();
    let mut found = Vec::new();
    for seg in &doc.segments {
        let target = seg.target.as_ref().unwrap_or(&none);
        let mut issues = prevod_qa::check(&seg.source, target, &ctx);
        if let Some(d) = &dict {
            issues.extend(prevod_qa::spelling(target, d));
        }
        if let Some(max) = seg.max_len {
            issues.extend(prevod_qa::length(target, max));
        }
        found.extend(issues.into_iter().map(|i| (seg.id.as_str(), i)));
    }
    let all = doc
        .segments
        .iter()
        .map(|s| (s.id.as_str(), &s.source, s.target.as_ref().unwrap_or(&none)));
    found.extend(prevod_qa::inconsistent(all));
    let blockers = found
        .iter()
        .any(|(_, i)| i.severity == prevod_qa::Severity::Blocker);
    let sev = |i: &prevod_qa::Issue| match i.severity {
        prevod_qa::Severity::Blocker => "blocker",
        prevod_qa::Severity::Warning => "warning",
    };
    let out = if json {
        let items: Vec<String> = found
            .iter()
            .map(|(id, i)| {
                format!(
                    "{{\"segment\": {}, \"code\": \"{}\", \"severity\": \"{}\", \"message\": {}, \"suggestion\": {}}}",
                    json_str(id),
                    i.code,
                    sev(i),
                    json_str(&i.message),
                    i.suggestion.as_deref().map_or("null".into(), json_str)
                )
            })
            .collect();
        format!(
            "{{\"file\": {}, \"issues\": [{}]}}",
            json_str(path),
            items.join(", ")
        )
    } else if found.is_empty() {
        format!("{path}: no issues")
    } else {
        let lines: Vec<String> = found
            .iter()
            .map(|(id, i)| format!("{path}: segment {id}: {} {}: {}", sev(i), i.code, i.message))
            .collect();
        lines.join("\n")
    };
    Ok((out, blockers))
}

// ponytail: UAX #29 words; CJK ideographs count one each. Tune to Trados counts if testers ask.
fn words(runs: &[Run]) -> usize {
    runs.iter()
        .map(|r| match r {
            Run::Text(t) => t.unicode_words().count(),
            Run::Tag { .. } => 0,
        })
        .sum()
}

const STATES: [(State, &str); 5] = [
    (State::New, "new"),
    (State::Draft, "draft"),
    (State::Translated, "translated"),
    (State::Confirmed, "confirmed"),
    (State::Rejected, "rejected"),
];

fn json_str(s: &str) -> String {
    let mut out = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out + "\""
}

fn inspect(path: &str, json: bool) -> Result<String, String> {
    let doc = load(path)?;
    let count = |st: State| doc.segments.iter().filter(|s| s.state == st).count();
    let total_words: usize = doc.segments.iter().map(|s| words(&s.source)).sum();
    let word_by = |st: State| -> usize {
        doc.segments
            .iter()
            .filter(|s| s.state == st)
            .map(|s| words(&s.source))
            .sum()
    };
    let src = doc.src_lang.as_deref().unwrap_or("?");
    let tgt = doc.tgt_lang.as_deref().unwrap_or("?");
    let locked = doc.segments.iter().filter(|s| s.locked).count();
    let (fmt_id, fmt_name) = match doc.format {
        prevod_core::Format::SdlXliff => ("sdlxliff", "SDLXLIFF"),
        prevod_core::Format::Xliff2 => ("xliff-2", "XLIFF 2"),
        prevod_core::Format::MqXliff => ("mqxliff", "MQXLIFF"),
        _ => ("xliff-1.2", "XLIFF 1.2"),
    };

    if json {
        let states: Vec<String> = STATES
            .iter()
            .map(|(st, name)| {
                format!(
                    "\"{name}\": {{\"segments\": {}, \"words\": {}}}",
                    count(*st),
                    word_by(*st)
                )
            })
            .collect();
        return Ok(format!(
            "{{\"file\": {}, \"format\": \"{fmt_id}\", \"source_language\": {}, \"target_language\": {}, \"segments\": {}, \"words\": {}, \"locked\": {}, \"states\": {{{}}}}}",
            json_str(path),
            json_str(src),
            json_str(tgt),
            doc.segments.len(),
            total_words,
            locked,
            states.join(", ")
        ));
    }
    let mut out = format!(
        "file:      {path}\nformat:    {fmt_name}\nlanguages: {src} -> {tgt}\nsegments:  {} ({} words, {locked} locked)\n",
        doc.segments.len(),
        total_words
    );
    for (st, name) in STATES {
        out += &format!(
            "  {name:<11}{:>6} segments {:>8} words\n",
            count(st),
            word_by(st)
        );
    }
    Ok(out.trim_end().to_string())
}
