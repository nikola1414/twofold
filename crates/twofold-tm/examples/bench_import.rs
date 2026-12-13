//! Rough import and candidate-lookup timing (bench/ is T-021):
//! cargo run --release -p twofold-tm --example bench_import -- 100000
use std::time::Instant;

use twofold_core::Run;

/// Pseudo-word number `k`: 3000 distinct words; low numbers are short and common.
fn word(k: usize) -> String {
    const SYL: [&str; 16] = [
        "ka", "to", "ri", "men", "sa", "lo", "pre", "dan", "ve", "su", "ne", "or", "fi", "tal",
        "bo", "gu",
    ];
    let mut w = String::new();
    let mut k = k + 1;
    while k > 0 {
        w += SYL[k % 16];
        k /= 16;
    }
    w
}

/// Deterministic 6-14 word sentence; word ranks follow a rough Zipf curve.
fn sentence(i: usize) -> String {
    let mut x = i.wrapping_mul(2654435761) | 1;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    let n = 6 + next() % 9;
    let words: Vec<String> = (0..n)
        .map(|_| {
            let u = (next() % 1_000_000) as f64 / 1_000_000.0;
            word((3000f64.powf(u) - 1.0) as usize)
        })
        .collect();
    words.join(" ") + "."
}

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(100_000);
    let mut x = String::from("<tmx version=\"1.4\"><header srclang=\"en\"/><body>\n");
    for i in 0..n {
        x += &format!(
            "<tu><tuv xml:lang=\"en\"><seg>{} <ph x=\"1\">{{1}}</ph></seg></tuv><tuv xml:lang=\"de\"><seg>Ziel {i}.</seg></tuv></tu>\n",
            sentence(i)
        );
    }
    x += "</body></tmx>\n";
    let mut tm = twofold_tm::Tm::in_memory().unwrap();
    let t = Instant::now();
    let added = tm.import_tmx(x.as_bytes()).unwrap().added;
    println!("import: {added} entries in {:?}", t.elapsed());

    let mut found = 0;
    let mut times: Vec<_> = (0..200)
        .map(|i| {
            // A stored sentence with one word changed: a typical fuzzy-match query.
            let mut q = sentence(i * 37 + 5);
            q.insert_str(q.len() / 2, " gutal");
            let q = vec![Run::Text(q)];
            let t = Instant::now();
            let c = tm
                .candidates(&q, "en", "de", twofold_tm::CANDIDATES)
                .unwrap();
            let took = t.elapsed();
            if c.iter()
                .any(|c| c.entry.target == format!("Ziel {}.", i * 37 + 5))
            {
                found += 1;
            }
            took
        })
        .collect();
    times.sort();
    println!(
        "candidates: p50 {:?}, p95 {:?}, near match found {found}/200",
        times[100], times[190]
    );
}
