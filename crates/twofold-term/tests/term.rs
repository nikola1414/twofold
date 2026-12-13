use std::path::PathBuf;

use twofold_term::{Term, Termbase};

fn corpus(name: &str) -> Vec<u8> {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/synthetic/term");
    std::fs::read(p.join(name)).unwrap()
}

fn term(lang: &str, text: &str, forbidden: bool) -> Term {
    Term {
        lang: lang.into(),
        text: text.into(),
        forbidden,
    }
}

#[test]
fn tbx_v2() {
    let tb = Termbase::from_tbx(&corpus("v2.tbx")).unwrap();
    assert_eq!(tb.concepts.len(), 2);
    assert_eq!(
        tb.concepts[0],
        vec![
            term("en", "file", false),
            term("de", "Datei", false),
            term("de", "File", true)
        ]
    );
    assert_eq!(tb.concepts[1][0].text, "save & close");
}

#[test]
fn tbx_v3() {
    let tb = Termbase::from_tbx(&corpus("v3.tbx")).unwrap();
    assert_eq!(
        tb.concepts,
        vec![vec![
            term("en-US", "user account", false),
            term("fr-FR", "compte utilisateur", false),
            term("fr-FR", "compte usager", true)
        ]]
    );
}

#[test]
fn csv() {
    let text = String::from_utf8(corpus("glossary.csv")).unwrap();
    let tb = Termbase::from_csv(&text).unwrap();
    assert_eq!(
        tb.concepts,
        vec![
            vec![term("en", "file", false), term("de", "Datei", false)],
            vec![term("en", "file", false), term("de", "File", true)],
            vec![
                term("en", "printer; network", false),
                term("de", "Netzwerk\"drucker", false)
            ],
        ]
    );
    assert!(Termbase::from_csv("en,de\n\"open,x\n").is_err());
}

#[test]
fn stemmed_and_exact_lookup() {
    let tb = Termbase::from_tbx(&corpus("v2.tbx")).unwrap();
    // "files" finds "file" by stem; the region is reported.
    let text = "Copy the Files now.";
    let hits = tb.lookup(text, "en-US", "de-DE");
    assert_eq!(hits.len(), 1);
    assert_eq!(&text[hits[0].span.0..hits[0].span.1], "Files");
    assert_eq!(hits[0].targets.len(), 2);
    assert!(hits[0].targets.iter().any(|t| t.forbidden));
    // Multi-word term.
    let hits = tb.lookup("Then save & close it.", "en", "de");
    assert_eq!(hits[0].source, "save & close");
    // No stemmer for Japanese: exact (lowercase) match still works.
    let tb = Termbase {
        concepts: vec![vec![
            term("ja", "ファイル", false),
            term("en", "file", false),
        ]],
    };
    assert_eq!(tb.lookup("ファイル を 開く", "ja", "en").len(), 1);
    assert!(tb.lookup("nothing", "ja", "en").is_empty());
}

#[test]
fn load_picks_the_format_by_extension() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/synthetic/term");
    let tbx = Termbase::load(&dir.join("v2.tbx")).unwrap();
    assert_eq!(tbx, Termbase::from_tbx(&corpus("v2.tbx")).unwrap());
    let csv = Termbase::load(&dir.join("glossary.csv")).unwrap();
    let text = String::from_utf8(corpus("glossary.csv")).unwrap();
    assert_eq!(csv, Termbase::from_csv(&text).unwrap());
    assert!(Termbase::load(&dir.join("missing.tbx")).is_err());
}
