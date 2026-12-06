//! `prevod` command line.

use std::process::ExitCode;

use prevod_core::{Run, State};
use prevod_xliff::Xliff12;
use unicode_segmentation::UnicodeSegmentation;

const USAGE: &str = "usage: prevod inspect <file> [--json]";

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let json = args.iter().any(|a| a == "--json");
    let rest: Vec<&str> = args
        .iter()
        .map(String::as_str)
        .filter(|a| *a != "--json")
        .collect();
    match rest.as_slice() {
        ["inspect", path] => match inspect(path, json) {
            Ok(out) => {
                println!("{out}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("prevod: {path}: {e}");
                ExitCode::FAILURE
            }
        },
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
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
    let bytes = std::fs::read(path).map_err(|e| e.to_string())?;
    let doc = Xliff12::parse(bytes).map_err(|e| e.0)?;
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
            "{{\"file\": {}, \"format\": \"xliff-1.2\", \"source_language\": {}, \"target_language\": {}, \"segments\": {}, \"words\": {}, \"locked\": {}, \"states\": {{{}}}}}",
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
        "file:      {path}\nformat:    XLIFF 1.2\nlanguages: {src} -> {tgt}\nsegments:  {} ({} words, {locked} locked)\n",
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
