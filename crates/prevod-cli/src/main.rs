//! `prevod` command line.

use std::process::ExitCode;

use prevod_core::{Run, State};
use prevod_xliff::Xliff12;
use unicode_segmentation::UnicodeSegmentation;

mod tm;

const USAGE: &str = "usage: prevod inspect <file> [--json]\n       prevod qa <file> [--json]";

fn usage() -> ExitCode {
    eprintln!("{USAGE}\n{}", tm::USAGE);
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
        ["qa", path] => (path, qa(path, json)),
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

/// Run QA on every segment that has a target. Returns the report and whether any blocker was found.
fn qa(path: &str, json: bool) -> Result<(String, bool), String> {
    let doc = load(path)?;
    let ctx = prevod_qa::Ctx {
        src_lang: doc.src_lang.clone().unwrap_or_default(),
        tgt_lang: doc.tgt_lang.clone().unwrap_or_default(),
    };
    let mut found = Vec::new();
    for seg in &doc.segments {
        if let Some(target) = &seg.target {
            for issue in prevod_qa::check(&seg.source, target, &ctx) {
                found.push((seg.id.as_str(), issue));
            }
        }
    }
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
