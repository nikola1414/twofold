//! Rough import timing: cargo run --release -p prevod-tm --example bench_import -- 100000
use std::time::Instant;

fn main() {
    let n: usize = std::env::args()
        .nth(1)
        .and_then(|a| a.parse().ok())
        .unwrap_or(100_000);
    let mut x = String::from("<tmx version=\"1.4\"><header srclang=\"en\"/><body>\n");
    for i in 0..n {
        x += &format!(
            "<tu creationdate=\"20240101T000000Z\"><prop type=\"x-client\">C{}</prop><tuv xml:lang=\"en\"><seg>Segment {i} with <ph x=\"1\">{{1}}</ph> some words about item {}.</seg></tuv><tuv xml:lang=\"de\"><seg>Segment {i} mit Woertern zu {}.</seg></tuv></tu>\n",
            i % 7,
            i * 3,
            i * 3
        );
    }
    x += "</body></tmx>\n";
    let mut tm = prevod_tm::Tm::in_memory().unwrap();
    let t = Instant::now();
    let added = tm.import_tmx(x.as_bytes()).unwrap().added;
    println!("{added} entries in {:?}", t.elapsed());
}
