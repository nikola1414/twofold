use std::fs;
use std::path::PathBuf;

use proptest::prelude::*;
use twofold_core::{Run, TagKind};
use twofold_tm::{Entry, Import, Tm, normalize};

const FILES: [(&str, usize); 5] = [
    ("01-basic.tmx", 4),
    ("02-tags.tmx", 5),
    ("03-multilang.tmx", 3),
    ("04-crlf-bom.tmx", 2),
    ("08-lang-variants.tmx", 3),
];

fn corpus(name: &str) -> Vec<u8> {
    fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/synthetic/tmx")
            .join(name),
    )
    .unwrap()
}

fn import(name: &str) -> Tm {
    let mut tm = Tm::in_memory().unwrap();
    tm.import_tmx(&corpus(name)[..]).unwrap();
    tm
}

#[test]
fn imports_every_corpus_file() {
    for (name, n) in FILES {
        let mut tm = Tm::in_memory().unwrap();
        assert_eq!(tm.import_tmx(&corpus(name)[..]).unwrap().added, n, "{name}");
        assert_eq!(tm.len().unwrap(), n, "{name}");
    }
}

#[test]
fn reads_entries_and_metadata() {
    let e = import("01-basic.tmx").entries().unwrap();
    let first = Entry {
        src_lang: "en-US".into(),
        tgt_lang: "de-DE".into(),
        source: "Hello world.".into(),
        target: "Hallo Welt.".into(),
        client: Some("Acme".into()),
        domain: Some("UI".into()),
        date: Some("20240115T120000Z".into()),
        ..Entry::default()
    };
    assert_eq!(e[0], first);
    assert_eq!(e[1].source, "Save &amp; close", "inner XML kept as written");
    assert_eq!(
        e[1].source_runs().unwrap(),
        vec![Run::Text("Save & close".into())]
    );
    assert_eq!(
        e[1].date.as_deref(),
        Some("20240301T080000Z"),
        "changedate wins"
    );
    assert_eq!(
        (e[2].client.as_deref(), e[2].domain.as_deref()),
        (Some("Globex"), Some("Legal"))
    );
    // Source found by header srclang even when it is not the first tuv.
    assert_eq!(
        (e[3].src_lang.as_str(), e[3].tgt_lang.as_str()),
        ("en-US", "de-DE")
    );
    assert_eq!(e[3].source, "Target first, source second.");

    let m = import("03-multilang.tmx").entries().unwrap();
    let pairs: Vec<_> = m
        .iter()
        .map(|e| (e.src_lang.as_str(), e.tgt_lang.as_str()))
        .collect();
    assert_eq!(pairs, [("en", "de"), ("en", "fr"), ("en", "de")]);

    let b = import("04-crlf-bom.tmx").entries().unwrap();
    assert_eq!(b[0].tgt_lang, "sr-Latn-RS");
}

#[test]
fn skipped_units_are_counted_never_silent() {
    let mut tm = Tm::in_memory().unwrap();
    let r = tm.import_tmx(&corpus("01-basic.tmx")[..]).unwrap();
    assert_eq!(
        r,
        Import {
            added: 4,
            skipped_no_source: 0,
            skipped_no_target: 1
        }
    );

    // Header en-US: en-GB and en match by primary subtag, EN-us exactly; de+fr has no
    // English at all; en-US alone has no target.
    let mut tm = Tm::in_memory().unwrap();
    let r = tm.import_tmx(&corpus("08-lang-variants.tmx")[..]).unwrap();
    assert_eq!(
        r,
        Import {
            added: 3,
            skipped_no_source: 1,
            skipped_no_target: 1
        }
    );
    let pairs: Vec<_> = tm
        .entries()
        .unwrap()
        .into_iter()
        .map(|e| (e.src_lang, e.tgt_lang))
        .collect();
    let want = [("en-GB", "de-DE"), ("en", "fr-FR"), ("EN-us", "de-DE")];
    assert_eq!(pairs, want.map(|(a, b)| (a.to_string(), b.to_string())));

    // srclang="*all*": the first tuv is the source, nothing is skipped.
    let mut tm = Tm::in_memory().unwrap();
    let r = tm.import_tmx(&corpus("03-multilang.tmx")[..]).unwrap();
    assert_eq!(
        r,
        Import {
            added: 3,
            skipped_no_source: 0,
            skipped_no_target: 0
        }
    );
}

#[test]
fn inline_tags_are_opaque_runs() {
    let e = import("02-tags.tmx").entries().unwrap();
    let runs = e[0].source_runs().unwrap();
    let kinds: Vec<_> = runs
        .iter()
        .map(|r| match r {
            Run::Text(t) => t.clone(),
            Run::Tag {
                kind, original_xml, ..
            } => format!("{kind:?}:{}", String::from_utf8_lossy(original_xml)),
        })
        .collect();
    assert_eq!(
        kinds,
        [
            "Click ",
            r#"Open:<bpt i="1" x="1">&lt;b&gt;</bpt>"#,
            "here",
            r#"Close:<ept i="1">&lt;/b&gt;</ept>"#,
            " now.",
        ]
    );
    // ph with a nested <sub> is one opaque tag.
    let ph = e[2].source_runs().unwrap();
    assert!(
        matches!(&ph[1], Run::Tag { kind: TagKind::Standalone, original_xml, .. }
        if original_xml == br#"<ph x="4">{1}<sub>note text</sub></ph>"#)
    );
    assert_eq!(
        e[4].source_runs().unwrap(),
        vec![
            Run::Text("CDATA ".into()),
            Run::Text("<raw> & stuff".into()),
            Run::Text(" kept".into()),
        ]
    );
}

#[test]
fn normalized_source_uses_placeholders() {
    let tm = import("01-basic.tmx");
    assert_eq!(tm.norms().unwrap()[2], "price: # eur <net>");
    let tags = import("02-tags.tmx");
    assert_eq!(tags.norms().unwrap()[0], "click \u{FFFC}here\u{FFFC} now.");
    let ws = import("04-crlf-bom.tmx");
    assert_eq!(ws.norms().unwrap()[1], "second entry with spaces.");
    assert_eq!(normalize(&vec![Run::Text("ÄB 12 x".into())]), "äb # x");
}

#[test]
fn import_export_import_keeps_every_entry() {
    let mut all = Tm::in_memory().unwrap();
    for (name, _) in FILES {
        let tm = import(name);
        let mut out = Vec::new();
        tm.export_tmx(&mut out).unwrap();
        let mut back = Tm::in_memory().unwrap();
        back.import_tmx(&out[..]).unwrap();
        assert_eq!(back.entries().unwrap(), tm.entries().unwrap(), "{name}");
        assert_eq!(back.norms().unwrap(), tm.norms().unwrap(), "{name}");
        all.import_tmx(&corpus(name)[..]).unwrap();
    }
    // Mixed source languages export with srclang="*all*" and still round-trip.
    let mut out = Vec::new();
    all.export_tmx(&mut out).unwrap();
    assert!(String::from_utf8_lossy(&out).contains(r#"srclang="*all*""#));
    let mut back = Tm::in_memory().unwrap();
    back.import_tmx(&out[..]).unwrap();
    assert_eq!(back.entries().unwrap(), all.entries().unwrap());
}

#[test]
fn stored_on_disk() {
    let path = std::env::temp_dir().join(format!("twofold-tm-{}.db", std::process::id()));
    let _ = fs::remove_file(&path);
    Tm::open(&path)
        .unwrap()
        .import_tmx(&corpus("01-basic.tmx")[..])
        .unwrap();
    assert_eq!(Tm::open(&path).unwrap().len().unwrap(), 4);
    fs::remove_file(&path).unwrap();
}

#[test]
fn malformed_tmx_is_an_error_and_stores_nothing() {
    let mut tm = Tm::in_memory().unwrap();
    for bad in [
        &b""[..],
        b"<other/>",
        b"<tmx version=\"1.4\"><body>",
        b"<tmx><body><tu><tuv xml:lang=\"en\"><seg>open",
        b"<tmx><body></tu></body></tmx>",
        b"<tmx/><tmx/>",
        b"\xff\xfe<\0t\0m\0x\0",
        b"\xff\xff\xff",
    ] {
        assert!(
            tm.import_tmx(bad).is_err(),
            "{:?}",
            String::from_utf8_lossy(bad)
        );
    }
    // Error after some good units: the whole import rolls back.
    let mut cut = corpus("01-basic.tmx");
    cut.truncate(cut.len() - 30);
    assert!(tm.import_tmx(&cut[..]).is_err());
    assert_eq!(tm.len().unwrap(), 0);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn random_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..400)) {
        let _ = Tm::in_memory().unwrap().import_tmx(&bytes[..]);
    }

    #[test]
    fn damaged_tmx_never_panics(
        file in prop::sample::select(vec!["01-basic.tmx", "02-tags.tmx", "03-multilang.tmx", "05-utf16le-bom.tmx", "06-utf16be-bom.tmx"]),
        edits in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>(), 0u8..3), 1..6),
    ) {
        let mut bytes = corpus(file);
        for (at, byte, op) in edits {
            let i = at.index(bytes.len() + 1);
            match op {
                0 if i < bytes.len() => bytes[i] = byte,
                1 => bytes.insert(i, byte),
                _ if i < bytes.len() => { bytes.remove(i); }
                _ => {}
            }
        }
        let mut tm = Tm::in_memory().unwrap();
        if tm.import_tmx(&bytes[..]).is_ok() {
            for e in tm.entries().unwrap() {
                let _ = e.source_runs();
                let _ = e.target_runs();
            }
            let mut out = Vec::new();
            tm.export_tmx(&mut out).unwrap();
        }
    }
}

#[test]
fn utf16_le_and_be_read_like_utf8() {
    let want = import("02-tags.tmx").entries().unwrap();
    for name in [
        "05-utf16le-bom.tmx",
        "06-utf16be-bom.tmx",
        "07-utf16le-nobom.tmx",
    ] {
        let got = import(name).entries().unwrap();
        // The UTF-16 files use CRLF; seg content has no line breaks, so entries match exactly.
        assert_eq!(got, want, "{name}");
    }
    // Tiny reads: every chunk boundary, including inside a surrogate pair.
    let bytes = corpus("06-utf16be-bom.tmx");
    let one = std::io::BufReader::with_capacity(1, &bytes[..]);
    let mut tm = Tm::in_memory().unwrap();
    tm.import_tmx(one).unwrap();
    assert_eq!(tm.entries().unwrap(), want);
}

#[test]
fn broken_utf16_is_an_error() {
    let mut odd = corpus("05-utf16le-bom.tmx");
    odd.push(b'x');
    // Lone high surrogate D83D inside the body.
    let mut lone = corpus("05-utf16le-bom.tmx");
    let at = lone.len() - 40;
    lone[at..at + 2].copy_from_slice(&[0x3D, 0xD8]);
    lone[at + 2..at + 4].copy_from_slice(&[b'a', 0]);
    for bad in [odd, lone, b"\xff\xfe<\0t\0".to_vec(), b"\xfe\xff".to_vec()] {
        assert!(Tm::in_memory().unwrap().import_tmx(&bad[..]).is_err());
    }
}

#[test]
fn context_gives_101() {
    let tmx = r#"<?xml version="1.0" encoding="UTF-8"?>
<tmx version="1.4"><header srclang="en-US" datatype="plaintext" segtype="sentence" adminlang="en-US" o-tmf="x" creationtool="x" creationtoolversion="1"/><body>
<tu><prop type="x-context-pre">Before  it.</prop><prop type="x-context-post">After it.</prop>
<tuv xml:lang="en-US"><seg>Save the file.</seg></tuv><tuv xml:lang="de-DE"><seg>Datei speichern.</seg></tuv></tu>
</body></tmx>"#;
    let mut tm = Tm::in_memory().unwrap();
    tm.import_tmx(tmx.as_bytes()).unwrap();
    let e = &tm.entries().unwrap()[0];
    assert_eq!(e.context_pre.as_deref(), Some("Before  it."));
    let q = vec![Run::Text("Save the file.".into())];
    let score = |prev, next| {
        let ctx = e.same_context(prev, next);
        twofold_tm::score(&q, &e.source_runs().unwrap(), ctx).score
    };
    assert_eq!(score(Some("Before it."), Some("After it.")), 101);
    assert_eq!(score(Some("Before it."), Some("Other.")), 100);
    assert_eq!(score(None, None), 100);
    // Context survives export and re-import.
    let mut out = Vec::new();
    tm.export_tmx(&mut out).unwrap();
    let mut again = Tm::in_memory().unwrap();
    again.import_tmx(out.as_slice()).unwrap();
    assert_eq!(again.entries().unwrap()[0], *e);
    // No stored context never gives 101.
    assert!(!Entry::default().same_context(Some("a"), Some("b")));
}

#[test]
fn upsert_adds_once_and_keeps_tags() {
    let tag = |id: &str, kind| Run::Tag {
        id: id.into(),
        kind,
        original_xml: vec![],
    };
    let src = vec![
        Run::Text("Click <".into()),
        tag("1", TagKind::Open),
        Run::Text("Save".into()),
        tag("1", TagKind::Close),
        tag("2", TagKind::Standalone),
    ];
    let xml = twofold_tm::seg_xml(&src);
    let mut tm = Tm::in_memory().unwrap();
    let mut e = Entry {
        src_lang: "en".into(),
        tgt_lang: "de".into(),
        source: xml,
        target: "Auf Speichern".into(),
        date: Some(twofold_tm::tmx_now()),
        context_pre: Some("Before.".into()),
        ..Entry::default()
    };
    tm.upsert(&e).unwrap();
    let back = tm.entries().unwrap()[0].source_runs().unwrap();
    let strip = |rt: &[Run]| {
        rt.iter()
            .map(|r| match r {
                Run::Tag { id, kind, .. } => format!("{id}{kind:?}"),
                Run::Text(t) => t.clone(),
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(strip(&back), strip(&src));
    e.target = "Klicken Sie auf Speichern".into();
    tm.upsert(&e).unwrap();
    assert_eq!(tm.len().unwrap(), 1);
    assert_eq!(tm.entries().unwrap()[0].target, e.target);
    // Other context: a separate entry.
    e.context_pre = None;
    tm.upsert(&e).unwrap();
    assert_eq!(tm.len().unwrap(), 2);
    assert_eq!(tm.candidates(&src, "en", "de", 5).unwrap().len(), 2);
    let d = twofold_tm::tmx_now();
    assert!(
        d.len() == 16 && d.starts_with("20") && d.ends_with('Z'),
        "{d}"
    );
}

#[test]
fn many_quick_upserts_stay_findable_and_unique() {
    let dir = std::env::temp_dir().join(format!("twofold-tm-many-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("m.sqlite");
    // Words, not digits: numbers normalize to the same placeholder.
    let word = |i: usize| -> String {
        [i / 26 % 26, i % 26]
            .iter()
            .map(|&k| (b'a' + k as u8) as char)
            .collect::<String>()
            .repeat(2)
    };
    let entry = |i: usize, t: &str| Entry {
        src_lang: "en".into(),
        tgt_lang: "de".into(),
        source: format!("Confirmed sentence {} about the printer.", word(i)),
        target: t.into(),
        ..Entry::default()
    };
    let n = 150;
    let mut tm = Tm::open(&path).unwrap();
    for i in 0..n {
        tm.upsert(&entry(i, "a")).unwrap();
        // Back-to-back re-confirm of the same segment updates, never duplicates.
        tm.upsert(&entry(i, "b")).unwrap();
    }
    tm.flush();
    assert_eq!(tm.len().unwrap(), n);
    let found = |tm: &Tm| {
        (0..n)
            .filter(|&i| {
                let q = vec![Run::Text(entry(i, "").source)];
                tm.candidates(&q, "en", "de", 5)
                    .unwrap()
                    .iter()
                    .any(|c| c.entry.source == entry(i, "").source && c.entry.target == "b")
            })
            .count()
    };
    assert_eq!(found(&tm), n);
    drop(tm);
    // Reopened: the index matches SQLite without a rebuild, everything still found.
    let tm = Tm::open(&path).unwrap();
    assert_eq!(found(&tm), n);
    drop(tm);
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn second_writer_gets_a_clear_message() {
    let dir = std::env::temp_dir().join(format!("twofold-tm-lock-{}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("m.sqlite");
    let mut a = Tm::open(&path).unwrap();
    a.upsert(&Entry {
        src_lang: "en".into(),
        tgt_lang: "de".into(),
        source: "Held open by the app.".into(),
        target: "Offen.".into(),
        ..Entry::default()
    })
    .unwrap();
    a.flush();
    // Like `twofold tm import` while the app has the memory open.
    let mut b = Tm::open(&path).unwrap();
    let e = b.import_tmx(&b"<tmx><body></body></tmx>"[..]).unwrap_err();
    assert!(e.0.contains("open in another Twofold process"), "{}", e.0);
    drop(b);
    drop(a);
    let _ = fs::remove_dir_all(&dir);
}
