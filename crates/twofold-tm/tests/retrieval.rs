//! Trigram candidate retrieval (T-016): near matches are in the top 50, unrelated text is not.

use twofold_core::{RichText, Run, TagKind};
use twofold_tm::{CANDIDATES, Tm, trigrams};

const ADJ: [&str; 8] = [
    "red", "large", "quiet", "broken", "new", "shared", "remote", "spare",
];
const NOUN: [&str; 10] = [
    "window", "account", "invoice", "server", "cable", "report", "folder", "license", "battery",
    "screen",
];
const VERB: [&str; 5] = ["stored", "listed", "missing", "locked", "visible"];
const PLACE: [&str; 5] = ["archive", "office", "garden", "warehouse", "dashboard"];

const PRINTER: &str = "The printer is out of paper.";

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;")
}

/// 2000 distractors built from shared vocabulary, plus a few known entries.
fn memory() -> Tm {
    let mut x = String::from("<tmx version=\"1.4\"><header srclang=\"en-US\"/><body>\n");
    let mut tu = |src: &str, tgt: &str, lang: &str| {
        x += &format!(
            "<tu><tuv xml:lang=\"en-US\"><seg>{src}</seg></tuv><tuv xml:lang=\"{lang}\"><seg>{}</seg></tuv></tu>\n",
            esc(tgt)
        );
    };
    for i in 0..2000 {
        let s = format!(
            "Item {i}: the {} {} is {} in the {}.",
            ADJ[i % 8],
            NOUN[(i / 8) % 10],
            VERB[(i / 80) % 5],
            PLACE[(i / 400) % 5]
        );
        tu(&esc(&s), "x", "de-DE");
    }
    tu(&esc(PRINTER), "Der Drucker hat kein Papier.", "de-DE");
    tu(
        "Click <ph x=\"1\">&lt;b/&gt;</ph> to save the file.",
        "Klicken Sie, um zu speichern.",
        "de-DE",
    );
    tu(
        "Total due: 1,250.00 EUR by Friday.",
        "Gesamt: 1.250,00 EUR bis Freitag.",
        "de-DE",
    );
    tu(&esc(PRINTER), "L'imprimante n'a plus de papier.", "FR-fr");
    x += "</body></tmx>\n";
    let mut tm = Tm::in_memory().unwrap();
    tm.import_tmx(x.as_bytes()).unwrap();
    tm
}

fn text(s: &str) -> RichText {
    vec![Run::Text(s.into())]
}

fn sources(tm: &Tm, q: &RichText, tgt: &str) -> Vec<String> {
    tm.candidates(q, "en-US", tgt, CANDIDATES)
        .unwrap()
        .into_iter()
        .map(|c| c.entry.source)
        .collect()
}

#[test]
fn exact_match_comes_first() {
    let tm = memory();
    let c = tm
        .candidates(&text(PRINTER), "en-US", "de-DE", CANDIDATES)
        .unwrap();
    assert_eq!(c[0].entry.source, PRINTER);
    assert_eq!(c[0].entry.target, "Der Drucker hat kein Papier.");
    assert!((c[0].overlap - 1.0).abs() < 1e-9);
    assert!(c.len() <= CANDIDATES);
    assert!(
        c.windows(2).all(|w| w[0].overlap >= w[1].overlap),
        "best first"
    );
}

#[test]
fn near_matches_are_in_the_top_50() {
    let tm = memory();
    for (query, want) in [
        (text("The printer is out of toner."), PRINTER),
        (text("the PRINTER is out of paper"), PRINTER),
        (text("Printer out of paper."), PRINTER),
        // Tags and numbers are placeholders in the normalized form.
        (
            text("Click  to save the file."),
            "Click <ph x=\"1\">&lt;b/&gt;</ph> to save the file.",
        ),
        (
            vec![
                Run::Text("Click ".into()),
                Run::Tag {
                    id: "9".into(),
                    kind: TagKind::Standalone,
                    original_xml: b"<x id=\"9\"/>".to_vec(),
                },
                Run::Text(" to save the files.".into()),
            ],
            "Click <ph x=\"1\">&lt;b/&gt;</ph> to save the file.",
        ),
        (
            text("Total due: 980.50 EUR by Friday."),
            "Total due: 1,250.00 EUR by Friday.",
        ),
        (
            text("Item 7: the spare window is stored in the archive."),
            "Item 7: the spare window is stored in the archive.",
        ),
    ] {
        let got = sources(&tm, &query, "de-DE");
        assert!(
            got.iter().any(|s| s == want),
            "{query:?} -> {:?}",
            &got[..got.len().min(5)]
        );
    }
}

#[test]
fn unrelated_text_is_not_returned() {
    let tm = memory();
    // Shares only common English trigrams with the printer entry; 2000 distractors rank higher or equal.
    let got = sources(
        &tm,
        &text("Restart the computer before the update."),
        "de-DE",
    );
    assert!(!got.iter().any(|s| s == PRINTER), "{got:?}");
    // No trigram in common at all: nothing.
    assert!(sources(&tm, &text("東京都の天気予報"), "de-DE").is_empty());
    assert!(sources(&tm, &text(""), "de-DE").is_empty());
}

#[test]
fn only_the_requested_language_pair() {
    let tm = memory();
    let fr = tm
        .candidates(&text(PRINTER), "en-us", "fr-FR", CANDIDATES)
        .unwrap();
    assert_eq!(fr.len(), 1, "language codes compare case-insensitively");
    assert_eq!(fr[0].entry.target, "L'imprimante n'a plus de papier.");
    assert!(
        tm.candidates(&text(PRINTER), "en-US", "it-IT", CANDIDATES)
            .unwrap()
            .is_empty()
    );
    assert_eq!(
        tm.candidates(&text(PRINTER), "en-US", "de-DE", 3)
            .unwrap()
            .len(),
        3
    );
}

#[test]
fn trigrams_are_padded_and_distinct() {
    let g = trigrams("aaaa");
    assert_eq!(g.into_iter().collect::<Vec<_>>(), [" aa", "aa ", "aaa"]);
    assert_eq!(trigrams("").len(), 0);
    assert_eq!(trigrams("中").into_iter().collect::<Vec<_>>(), [" 中 "]);
}

#[test]
fn later_imports_are_indexed_too() {
    let mut tm = memory();
    let more = format!(
        "<tmx version=\"1.4\"><header srclang=\"en-US\"/><body><tu><tuv xml:lang=\"en-US\"><seg>{}</seg></tuv><tuv xml:lang=\"de-DE\"><seg>Zweite Datei.</seg></tuv></tu></body></tmx>",
        esc(PRINTER)
    );
    tm.import_tmx(more.as_bytes()).unwrap();
    let c = tm.candidates(&text(PRINTER), "en-US", "de-DE", 2).unwrap();
    let targets: Vec<_> = c.iter().map(|c| c.entry.target.as_str()).collect();
    assert_eq!(targets, ["Der Drucker hat kein Papier.", "Zweite Datei."]);
}

#[test]
fn index_on_disk_is_rebuilt_when_missing_or_stale() {
    let dir = std::env::temp_dir().join(format!("twofold-tm-reindex-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let db = dir.join("tm.sqlite");
    let idx = dir.join("tm.sqlite.idx");
    let tmx = format!(
        "<tmx version=\"1.4\"><header srclang=\"en-US\"/><body><tu><tuv xml:lang=\"en-US\"><seg>{PRINTER}</seg></tuv><tuv xml:lang=\"de-DE\"><seg>Kein Papier.</seg></tuv></tu></body></tmx>"
    );
    Tm::open(&db).unwrap().import_tmx(tmx.as_bytes()).unwrap();
    let found = |tm: &Tm| sources(tm, &text(PRINTER), "de-DE") == [PRINTER];

    // Deleted index: rebuilt from SQLite on open.
    std::fs::remove_dir_all(&idx).unwrap();
    assert!(found(&Tm::open(&db).unwrap()));

    // An index with another schema (older layout): replaced, then rebuilt.
    std::fs::remove_dir_all(&idx).unwrap();
    let mut sb = tantivy::schema::Schema::builder();
    sb.add_text_field("old", tantivy::schema::STRING);
    std::fs::create_dir_all(&idx).unwrap();
    tantivy::Index::create_in_dir(&idx, sb.build()).unwrap();
    assert!(found(&Tm::open(&db).unwrap()));

    std::fs::remove_dir_all(&dir).unwrap();
}
