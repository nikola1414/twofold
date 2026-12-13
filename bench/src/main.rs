//! TM benchmark (architecture 4.4): synthetic TMX, import time, lookup p50/p95.
//!
//! `cargo run --release -p twofold-bench -- <entries> [queries] [--check <baseline>]`
//! `cargo run --release -p twofold-bench -- <entries> [confirms] --confirm`: confirm latency
//! (Ctrl+Enter in the app, writing to the memory) instead of lookups.
//! Everything is generated from a fixed seed, so a run is reproducible on one machine.
//! `--check` is the CI regression gate: see `bench/baseline.txt`.

use std::io::{BufReader, BufWriter, Write};
use std::time::Instant;

use twofold_core::{RichText, Run};
use twofold_tm::{CANDIDATES, Tm};

/// xorshift64*: tiny, fixed-seed, no dependency.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }
    fn below(&mut self, n: usize) -> usize {
        (self.next() % n as u64) as usize
    }
}

/// A synthetic vocabulary: syllable words, with a Zipf-like pick so common words repeat
/// the way they do in real text.
struct Words(Vec<String>);

impl Words {
    fn new(rng: &mut Rng, n: usize) -> Words {
        // Letters weighted roughly like English, alternating consonant/vowel runs.
        const C: &[u8] = b"tnshrdlcmwfgypbvkjxqz";
        const V: &[u8] = b"eaoiu";
        let words = (0..n)
            .map(|_| {
                let len = 2 + rng.below(4) + rng.below(5);
                (0..len)
                    .map(|i| {
                        let set = if (i + rng.below(3)).is_multiple_of(2) {
                            C
                        } else {
                            V
                        };
                        // Square pick: early (common) letters more often.
                        let r = rng.below(set.len());
                        set[r * r / set.len()] as char
                    })
                    .collect()
            })
            .collect();
        Words(words)
    }
    fn pick(&self, rng: &mut Rng) -> &str {
        // Square of a uniform pick: low indexes (common words) come up far more often.
        let r = rng.below(self.0.len());
        &self.0[r * r / self.0.len()]
    }
}

/// 3 to 32 words, most around 10 to 18, sometimes with a number.
fn sentence(rng: &mut Rng, w: &Words) -> String {
    let len = 3 + rng.below(10) + rng.below(10) + rng.below(10);
    let mut s: Vec<String> = (0..len).map(|_| w.pick(rng).to_string()).collect();
    if rng.below(5) == 0 {
        let i = rng.below(len);
        s[i] = rng.below(10_000).to_string();
    }
    let mut out = s.join(" ");
    out[..1].make_ascii_uppercase();
    out + "."
}

/// Changes one word in three of every four queries (fuzzy), keeps the rest exact.
fn perturb(rng: &mut Rng, w: &Words, s: &str) -> String {
    if rng.below(4) == 0 {
        return s.to_string();
    }
    let mut words: Vec<&str> = s.trim_end_matches('.').split(' ').collect();
    let i = rng.below(words.len());
    words[i] = w.pick(rng);
    words.join(" ") + "."
}

fn pct(sorted: &[f64], p: f64) -> f64 {
    sorted[((sorted.len() - 1) as f64 * p).round() as usize]
}

/// Prints warnings and errors of the libraries (tantivy reports worker failures here).
struct Stderr;

impl log::Log for Stderr {
    fn enabled(&self, m: &log::Metadata) -> bool {
        m.level() <= log::Level::Warn
    }
    fn log(&self, r: &log::Record) {
        if self.enabled(r.metadata()) {
            eprintln!("{} {}: {}", r.level(), r.target(), r.args());
        }
    }
    fn flush(&self) {}
}

/// What one run measured.
struct Measured {
    row: String,
    import_s: f64,
    p95_ms: f64,
}

fn confirms(
    dir: &std::path::Path,
    db: &std::path::Path,
    sample: &[String],
    tw: &Words,
    rng: &mut Rng,
) -> String {
    let src_words = Words::new(rng, 20_000);
    let mut units = String::new();
    let srcs: Vec<String> = (0..sample.len())
        .map(|i| {
            if i % 2 == 0 {
                sample[i].clone()
            } else {
                sentence(rng, &src_words)
            }
        })
        .collect();
    for (i, s) in srcs.iter().enumerate() {
        units += &format!(
            "<trans-unit id=\"{i}\"><source>{s}</source></trans-unit>
"
        );
    }
    let file = dir.join("doc.xlf");
    std::fs::write(
        &file,
        format!("<?xml version=\"1.0\"?><xliff version=\"1.2\"><file source-language=\"en-US\" target-language=\"de-DE\"><body>
{units}</body></file></xliff>"),
    )
    .unwrap();
    std::fs::write(
        dir.join("twofold.json"),
        format!(
            "{{\"tm\": {:?}}}",
            db.file_name().unwrap().to_str().unwrap()
        ),
    )
    .unwrap();
    let mut s = twofold_app::Session::open(&file).unwrap();
    let mut ms = Vec::new();
    // Think time between confirms (0 = back to back).
    let gap: u64 = std::env::var("TWOFOLD_BENCH_GAP_MS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(300);
    for i in 0..srcs.len() {
        std::thread::sleep(std::time::Duration::from_millis(gap));
        let t = Instant::now();
        s.set_target(&i.to_string(), &sentence(rng, tw), true)
            .unwrap();
        ms.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    drop(s);
    let tm = Tm::open(db).unwrap();
    // Every confirmed segment is findable at 100% or more.
    let found = srcs
        .iter()
        .filter(|q| {
            let q = vec![Run::Text(q.to_string())];
            tm.candidates(&q, "en-US", "de-DE", CANDIDATES)
                .unwrap()
                .iter()
                .any(|c| twofold_tm::score(&q, &c.entry.source_runs().unwrap(), false).score >= 100)
        })
        .count();
    ms.sort_by(f64::total_cmp);
    format!(
        "| {} | {} | {:.1} ms | {:.1} ms | {:.1} ms | {} | {found}/{} |",
        tm.len().unwrap(),
        ms.len(),
        pct(&ms, 0.5),
        pct(&ms, 0.95),
        ms[ms.len() - 1],
        tm.index_segments(),
        srcs.len()
    )
}

fn run(n: usize, queries: usize, confirm: bool) -> Measured {
    let dir = std::env::temp_dir().join(format!("twofold-bench-{n}"));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let tmx = dir.join("tm.tmx");
    let db = dir.join("tm.sqlite");

    let mut rng = Rng(0x5EED_2026);
    let src_words = Words::new(&mut rng, 20_000);
    let tgt_words = Words::new(&mut rng, 20_000);
    let mut sample = Vec::new();
    let t = Instant::now();
    {
        let mut f = BufWriter::new(std::fs::File::create(&tmx).unwrap());
        writeln!(f, "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<tmx version=\"1.4\">\n <header srclang=\"en-US\" datatype=\"plaintext\" segtype=\"sentence\" adminlang=\"en-US\" o-tmf=\"bench\" creationtool=\"twofold-bench\" creationtoolversion=\"1\"/>\n <body>").unwrap();
        let every = (n / queries).max(1);
        for i in 0..n {
            let s = sentence(&mut rng, &src_words);
            let tr = sentence(&mut rng, &tgt_words);
            writeln!(f, "  <tu><tuv xml:lang=\"en-US\"><seg>{s}</seg></tuv><tuv xml:lang=\"de-DE\"><seg>{tr}</seg></tuv></tu>").unwrap();
            if i.is_multiple_of(every) && sample.len() < queries {
                sample.push(s);
            }
        }
        writeln!(f, " </body>\n</tmx>").unwrap();
    }
    let gen_s = t.elapsed().as_secs_f64();
    let size = std::fs::metadata(&tmx).unwrap().len();

    let mut tm = Tm::open(&db).unwrap();
    let t = Instant::now();
    let imp = tm
        .import_tmx(BufReader::new(std::fs::File::open(&tmx).unwrap()))
        .unwrap();
    let import_s = t.elapsed().as_secs_f64();
    assert_eq!(imp.added, n);
    if confirm {
        drop(tm);
        let row = confirms(&dir, &db, &sample, &tgt_words, &mut rng);
        let _ = std::fs::remove_dir_all(&dir);
        return Measured {
            row,
            import_s,
            p95_ms: 0.0,
        };
    }

    // Half the queries come from the memory (exact or one word changed), half are new text.
    let qs: Vec<RichText> = sample
        .iter()
        .enumerate()
        .map(|(i, s)| {
            let q = if i % 2 == 0 {
                perturb(&mut rng, &src_words, s)
            } else {
                sentence(&mut rng, &src_words)
            };
            vec![Run::Text(q)]
        })
        .collect();
    // Warm-up, then the timed run: candidates plus scoring, like `twofold tm lookup`.
    for q in qs.iter().take(20) {
        tm.candidates(q, "en-US", "de-DE", CANDIDATES).unwrap();
    }
    let mut ms = Vec::with_capacity(qs.len());
    let mut cand_ms = Vec::with_capacity(qs.len());
    let mut hits = 0;
    for q in &qs {
        let t = Instant::now();
        let mut best = 0;
        let cands = tm.candidates(q, "en-US", "de-DE", CANDIDATES).unwrap();
        cand_ms.push(t.elapsed().as_secs_f64() * 1000.0);
        for c in cands {
            let src = c.entry.source_runs().unwrap();
            best = best.max(twofold_tm::score(q, &src, false).score);
        }
        ms.push(t.elapsed().as_secs_f64() * 1000.0);
        hits += usize::from(best >= twofold_tm::MIN_SCORE);
    }
    ms.sort_by(f64::total_cmp);
    cand_ms.sort_by(f64::total_cmp);
    eprintln!(
        "retrieval only: p50 {:.2} ms, p95 {:.2} ms",
        pct(&cand_ms, 0.5),
        pct(&cand_ms, 0.95)
    );
    let row = format!(
        "| {n} | {:.1} MB | {gen_s:.1} s | {import_s:.1} s | {:.2} ms | {:.2} ms | {} | {hits}/{} |",
        size as f64 / 1e6,
        pct(&ms, 0.5),
        pct(&ms, 0.95),
        qs.len(),
        qs.len()
    );
    let _ = std::fs::remove_dir_all(&dir);
    Measured {
        row,
        import_s,
        p95_ms: pct(&ms, 0.95),
    }
}

/// A run may fail the gate only if every attempt does: shared CI machines are noisy, a real
/// regression is slow every time.
const ATTEMPTS: usize = 3;
/// A figure may be this much above the baseline (50%).
const LIMIT: f64 = 1.5;

/// `key=value` lines of the baseline file; `#` starts a comment.
fn baseline(path: &str, key: &str) -> f64 {
    let text = std::fs::read_to_string(path).unwrap_or_else(|e| panic!("{path}: {e}"));
    text.lines()
        .filter_map(|l| l.split('#').next()?.split_once('='))
        .find(|(k, _)| k.trim() == key)
        .and_then(|(_, v)| v.trim().parse().ok())
        .unwrap_or_else(|| panic!("{path}: no number for {key}"))
}

fn main() {
    let _ = log::set_logger(&Stderr).map(|()| log::set_max_level(log::LevelFilter::Warn));
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let confirm = args.iter().any(|a| a == "--confirm");
    args.retain(|a| a != "--confirm");
    let check = args.iter().position(|a| a == "--check").map(|i| {
        let file = args.get(i + 1).cloned().expect("--check needs a file");
        args.drain(i..=i + 1);
        file
    });
    let n: usize = args.first().and_then(|a| a.parse().ok()).unwrap_or(100_000);
    let queries: usize = args.get(1).and_then(|a| a.parse().ok()).unwrap_or(1_000);
    let Some(file) = check else {
        println!("{}", run(n, queries, confirm).row);
        return;
    };
    let (max_import, max_p95) = (
        baseline(&file, "import_s") * LIMIT,
        baseline(&file, "lookup_p95_ms") * LIMIT,
    );
    for attempt in 1..=ATTEMPTS {
        let r = run(n, queries, false);
        println!("{}", r.row);
        println!(
            "attempt {attempt}: import {:.2} s (max {max_import:.2}), lookup p95 {:.2} ms (max {max_p95:.2})",
            r.import_s, r.p95_ms
        );
        if r.import_s <= max_import && r.p95_ms <= max_p95 {
            println!("bench check: ok");
            return;
        }
    }
    eprintln!("bench check: FAILED, more than 50% over {file} in all {ATTEMPTS} attempts");
    std::process::exit(1);
}
