//! `prevod tm import|lookup|export`: named memories in the per-user data dir.

use std::path::PathBuf;

use prevod_core::Run;
use prevod_tm::{Band, CANDIDATES, MIN_SCORE, Tm};

use crate::json_str;

pub const USAGE: &str = "       prevod tm import <file.tmx> --name <tm>\n       prevod tm lookup \"<text>\" --tm <tm> [--src <lang> --tgt <lang>] [--prev \"<text>\" --next \"<text>\"] [--json]\n       prevod tm export --tm <tm> [-o <file.tmx>]";

/// How many matches lookup shows.
const SHOWN: usize = 5;

/// `PREVOD_DATA_DIR`, else the platform's per-user data dir, plus `prevod`.
fn data_dir() -> Result<PathBuf, String> {
    if let Some(d) = std::env::var_os("PREVOD_DATA_DIR") {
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
        .ok_or("no per-user data dir; set PREVOD_DATA_DIR")?
        .join("prevod"))
}

fn tm_path(name: &str) -> Result<PathBuf, String> {
    let ok = !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && !name.starts_with('.');
    if !ok {
        return Err(format!("bad TM name {name:?}: use letters, digits, - _ ."));
    }
    Ok(data_dir()?.join("tm").join(format!("{name}.sqlite")))
}

pub fn open_existing(name: &str) -> Result<Tm, String> {
    let path = tm_path(name)?;
    if !path.exists() {
        return Err(format!(
            "no TM named {name:?} (looked in {})",
            path.display()
        ));
    }
    Tm::open(&path).map_err(|e| e.0)
}

fn flag<'a>(args: &[&'a str], name: &str) -> Option<&'a str> {
    args.windows(2).find(|w| w[0] == name).map(|w| w[1])
}

fn text(runs: &[Run]) -> String {
    runs.iter()
        .map(|r| match r {
            Run::Text(t) => t.clone(),
            Run::Tag { original_xml, .. } => String::from_utf8_lossy(original_xml).into_owned(),
        })
        .collect()
}

/// `args` starts after `tm`. `Err(None)` means bad usage.
pub fn run(args: &[&str], json: bool) -> Result<String, Option<String>> {
    match args {
        ["import", file, ..] if flag(args, "--name").is_some() => {
            import(file, flag(args, "--name").unwrap()).map_err(Some)
        }
        ["lookup", query, ..] if flag(args, "--tm").is_some() => lookup(
            query,
            flag(args, "--tm").unwrap(),
            flag(args, "--src"),
            flag(args, "--tgt"),
            (flag(args, "--prev"), flag(args, "--next")),
            json,
        )
        .map_err(Some),
        ["export", ..] if flag(args, "--tm").is_some() => {
            export(flag(args, "--tm").unwrap(), flag(args, "-o")).map_err(Some)
        }
        _ => Err(None),
    }
}

fn import(file: &str, name: &str) -> Result<String, String> {
    let path = tm_path(name)?;
    std::fs::create_dir_all(path.parent().unwrap()).map_err(|e| e.to_string())?;
    let mut tm = Tm::open(&path).map_err(|e| e.0)?;
    let f = std::fs::File::open(file).map_err(|e| format!("{file}: {e}"))?;
    let r = tm
        .import_tmx(std::io::BufReader::new(f))
        .map_err(|e| format!("{file}: {}", e.0))?;
    Ok(format!(
        "{file}: {} entries added to TM {name:?} ({} total); skipped: {} without source, {} without target",
        r.added,
        tm.len().map_err(|e| e.0)?,
        r.skipped_no_source,
        r.skipped_no_target
    ))
}

fn lookup(
    query: &str,
    name: &str,
    src: Option<&str>,
    tgt: Option<&str>,
    (prev, next): (Option<&str>, Option<&str>),
    json: bool,
) -> Result<String, String> {
    let tm = open_existing(name)?;
    let (src, tgt) = match (src, tgt) {
        (Some(s), Some(t)) => (s.to_string(), t.to_string()),
        _ => {
            let pairs = tm.pairs().map_err(|e| e.0)?;
            match pairs.as_slice() {
                [p] => p.clone(),
                [] => return Err(format!("TM {name:?} is empty")),
                _ => {
                    let list: Vec<String> =
                        pairs.iter().map(|(s, t)| format!("{s}->{t}")).collect();
                    return Err(format!(
                        "TM {name:?} has several language pairs ({}); pass --src and --tgt",
                        list.join(", ")
                    ));
                }
            }
        }
    };
    let q = vec![Run::Text(query.to_string())];
    let mut found = Vec::new();
    for c in tm.candidates(&q, &src, &tgt, CANDIDATES).map_err(|e| e.0)? {
        let source = c.entry.source_runs().map_err(|e| e.0)?;
        let m = prevod_tm::score(&q, &source, c.entry.same_context(prev, next));
        if m.score >= MIN_SCORE {
            let target = c.entry.target_runs().map_err(|e| e.0)?;
            found.push((m.score, m.band, text(&source), text(&target)));
        }
    }
    found.sort_by_key(|a| std::cmp::Reverse(a.0));
    found.truncate(SHOWN);

    if json {
        let band = |b: Option<Band>| match b {
            Some(Band::Context) => "101",
            Some(Band::Exact) => "100",
            Some(Band::High) => "95-99",
            Some(Band::Mid) => "85-94",
            Some(Band::Low) => "75-84",
            None => "none",
        };
        let items: Vec<String> = found
            .iter()
            .map(|(s, b, src, tgt)| {
                format!(
                    "{{\"score\": {s}, \"band\": \"{}\", \"source\": {}, \"target\": {}}}",
                    band(*b),
                    json_str(src),
                    json_str(tgt)
                )
            })
            .collect();
        return Ok(format!(
            "{{\"query\": {}, \"tm\": {}, \"source_language\": {}, \"target_language\": {}, \"matches\": [{}]}}",
            json_str(query),
            json_str(name),
            json_str(&src),
            json_str(&tgt),
            items.join(", ")
        ));
    }
    if found.is_empty() {
        return Ok(format!("no matches of {MIN_SCORE}% or more"));
    }
    let lines: Vec<String> = found
        .iter()
        .map(|(s, _, src, tgt)| format!("{s:>3}%  {src}\n      {tgt}"))
        .collect();
    Ok(lines.join("\n"))
}

fn export(name: &str, out: Option<&str>) -> Result<String, String> {
    let tm = open_existing(name)?;
    match out {
        Some(path) => {
            let f = std::fs::File::create(path).map_err(|e| format!("{path}: {e}"))?;
            tm.export_tmx(std::io::BufWriter::new(f)).map_err(|e| e.0)?;
            Ok(format!(
                "{path}: {} entries exported",
                tm.len().map_err(|e| e.0)?
            ))
        }
        None => {
            let mut buf = Vec::new();
            tm.export_tmx(&mut buf).map_err(|e| e.0)?;
            Ok(String::from_utf8(buf)
                .map_err(|e| e.to_string())?
                .trim_end()
                .to_string())
        }
    }
}
