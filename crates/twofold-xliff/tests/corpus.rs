use std::fs;
use std::path::PathBuf;

use twofold_core::{Run, State};
use twofold_xliff::{Edit, Xliff12};

/// Public samples from real tools (see corpus/real/CREDITS.md), nested by source.
fn walk(dir: &std::path::Path, out: &mut Vec<PathBuf>) {
    for e in fs::read_dir(dir).into_iter().flatten().flatten() {
        let p = e.path();
        if p.is_dir() {
            walk(&p, out);
        } else {
            out.push(p);
        }
    }
}

fn corpus() -> Vec<(PathBuf, Vec<u8>)> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/synthetic");
    let mut paths: Vec<_> = ["xliff12", "sdlxliff", "xliff2", "mqxliff"]
        .iter()
        .flat_map(|d| fs::read_dir(root.join(d)).unwrap())
        .map(|e| e.unwrap().path())
        .collect();
    walk(&root.join("../real"), &mut paths);
    let mut v: Vec<_> = paths
        .into_iter()
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e == "xlf" || e == "sdlxliff" || e == "mqxliff")
        })
        .map(|p| {
            let b = fs::read(&p).unwrap();
            (p, b)
        })
        .collect();
    v.sort();
    assert!(v.len() >= 24, "corpus missing");
    v
}

#[test]
fn noop_save_is_byte_identical() {
    for (path, bytes) in corpus() {
        let doc = Xliff12::parse(bytes.clone()).unwrap();
        assert!(!doc.segments.is_empty(), "{path:?}");
        assert_eq!(doc.save(&[]).unwrap(), bytes, "{path:?}");
    }
}

#[test]
fn editing_each_segment_changes_only_its_spans() {
    for (path, bytes) in corpus() {
        let doc = Xliff12::parse(bytes.clone()).unwrap();
        // Every segment in small files; a sample in the large one.
        let step = (doc.segments.len() / 50).max(1);
        for seg in doc.segments.iter().step_by(step).filter(|s| !s.locked) {
            let mut target = seg.source.clone();
            match target.last_mut() {
                Some(Run::Text(t)) => t.push_str(" & <edited>"),
                _ => target.push(Run::Text(" & <edited>".into())),
            }
            let edit = [Edit {
                id: seg.id.clone(),
                target: target.clone(),
                state: State::Draft,
            }];
            // save() copies everything outside the patch ranges, so checking the
            // ranges proves no other byte can change.
            let spans = seg.target_spans();
            for (range, _) in doc
                .patches(&edit)
                .unwrap_or_else(|e| panic!("{path:?}: {e:?} {:?}", seg.source))
            {
                assert!(
                    spans
                        .iter()
                        .any(|s| s.start <= range.start && range.end <= s.end),
                    "{path:?} {}: patch {range:?} outside {spans:?}",
                    seg.id
                );
            }
            let out = doc
                .save(&edit)
                .unwrap_or_else(|e| panic!("{path:?}: {e:?}"));
            let re = Xliff12::parse(out)
                .unwrap_or_else(|e| panic!("{path:?} {}: reparse failed: {e:?}", seg.id));
            assert_eq!(re.segments.len(), doc.segments.len());
            for (old, new) in doc.segments.iter().zip(&re.segments) {
                if old.id == seg.id {
                    assert_eq!(new.target.as_ref(), Some(&target), "{path:?} {}", seg.id);
                    // SDLXLIFF without <sdl:seg-defs> has nowhere to store a status.
                    let no_defs = path.extension().is_some_and(|e| e == "sdlxliff")
                        && !bytes.windows(9).any(|w| w == b"<sdl:seg ");
                    if !no_defs {
                        assert_eq!(new.state, State::Draft, "{path:?} {}", seg.id);
                    }
                } else {
                    assert_eq!(
                        (&old.target, old.state),
                        (&new.target, new.state),
                        "{path:?} {} changed",
                        old.id
                    );
                }
            }
        }
    }
}

fn load(name: &str) -> Xliff12 {
    // "xliff2/x.xlf" picks a folder; bare names go by extension.
    let (dir, name) = match name.split_once('/') {
        Some(pair) => pair,
        None if name.ends_with(".sdlxliff") => ("sdlxliff", name),
        None => ("xliff12", name),
    };
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/synthetic")
        .join(dir)
        .join(name);
    Xliff12::parse(fs::read(p).unwrap()).unwrap()
}

#[test]
fn reads_content() {
    assert_eq!(load("12-large.xlf").segments.len(), 2500);

    let e = load("13-entities-cdata.xlf");
    assert_eq!(
        e.segments[0].source,
        vec![Run::Text("A & B < C \u{a9} \u{263a}".into())]
    );
    assert_eq!(
        e.segments[1].source,
        vec![Run::Text("Raw <b>markup</b>".into())]
    );

    let n = load("02-nested-tags.xlf");
    let tags: Vec<_> = n.segments[0]
        .source
        .iter()
        .filter_map(|r| match r {
            Run::Tag { original_xml, .. } => Some(String::from_utf8(original_xml.clone()).unwrap()),
            _ => None,
        })
        .collect();
    assert_eq!(tags, ["<g id=\"1\">", "<g id=\"2\">", "</g>", "</g>"]);
    assert_eq!(n.segments[2].target, None);

    let l = load("05-locked.xlf");
    assert!(l.segments[0].locked && l.segments[1].locked && !l.segments[2].locked);
    assert_eq!(l.segments[1].state, State::Confirmed);

    let m = load("04-missing-targets.xlf");
    assert!(
        m.segments
            .iter()
            .all(|s| s.target.is_none() && s.state == State::New)
    );
}

#[test]
fn malformed_input_is_an_error_not_a_panic() {
    for bad in [
        &b"<xliff><trans-unit id=\"1\"><source>x"[..],
        b"<a></b>",
        b"\xff\xfe",
        b"",
        b"<other/>",
        b"<xliff version=\"1.2\"><file><body>",
    ] {
        assert!(
            Xliff12::parse(bad.to_vec()).is_err(),
            "{:?}",
            String::from_utf8_lossy(bad)
        );
    }
}

#[test]
fn reads_sdlxliff() {
    use twofold_core::Format;
    let c = load("01-conf-levels.sdlxliff");
    assert_eq!(c.format, Format::SdlXliff);
    let states: Vec<_> = c.segments.iter().map(|s| s.state).collect();
    use State::*;
    assert_eq!(
        states,
        [New, Draft, Translated, Confirmed, Confirmed, Rejected]
    );
    assert_eq!(load("01-basic.xlf").format, Format::Xliff12);

    let m = load("02-multi-segment.sdlxliff");
    let ids: Vec<_> = m.segments.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(ids, ["1", "2", "3"]);
    assert_eq!(m.segments[1].target, Some(vec![]));
    assert_eq!(
        m.segments[0].source,
        vec![Run::Text("First sentence. ".into())]
    );

    let t = load("03-tags-locked.sdlxliff");
    assert!(!t.segments[0].locked && t.segments[1].locked);
    assert_eq!(t.segments[0].source.len(), 7, "{:?}", t.segments[0].source);
}

#[test]
fn sdl_state_new_removes_conf() {
    let d = load("01-conf-levels.sdlxliff");
    let out = d
        .save(&[Edit {
            id: "2".into(),
            target: vec![],
            state: State::New,
        }])
        .unwrap();
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains(r#"<sdl:seg id="2" />"#), "{text}");
    assert!(text.contains(r#"<mrk mtype="seg" mid="2"></mrk>"#));
}

#[test]
fn locked_segments_cannot_be_edited() {
    for name in ["05-locked.xlf", "03-tags-locked.sdlxliff"] {
        let d = load(name);
        let locked: Vec<_> = d.segments.iter().filter(|s| s.locked).collect();
        assert!(!locked.is_empty(), "{name}");
        for s in locked {
            let edit = [Edit {
                id: s.id.clone(),
                target: vec![],
                state: State::Draft,
            }];
            assert!(d.save(&edit).is_err(), "{name} {}", s.id);
            assert!(d.patches(&edit).is_err(), "{name} {}", s.id);
        }
    }
}

#[test]
fn reads_xliff2() {
    use State::*;
    use twofold_core::Format;
    let d = load("xliff2/01-states.xlf");
    assert_eq!(d.format, Format::Xliff2);
    assert_eq!(
        (d.src_lang.as_deref(), d.tgt_lang.as_deref()),
        (Some("en-US"), Some("fr-FR"))
    );
    let st: Vec<_> = d.segments.iter().map(|s| s.state).collect();
    assert_eq!(
        st,
        [
            New, Translated, Translated, Confirmed, Translated, New, Translated
        ]
    );
    assert_eq!(d.segments[0].id, "u1/s1");
    assert_eq!(d.segments[0].target, None);
    assert_eq!(d.segments[5].target, Some(vec![]));

    let m = load("xliff2/02-multi-segment.xlf");
    let ids: Vec<_> = m.segments.iter().map(|s| s.id.as_str()).collect();
    assert_eq!(
        ids,
        ["u1/s1", "u1/s2", "u1/3"],
        "ignorable skipped, missing id numbered"
    );

    let i = load("xliff2/03-inline-locked.xlf");
    let tags = i.segments[0]
        .source
        .iter()
        .filter(|r| matches!(r, Run::Tag { .. }))
        .count();
    assert_eq!(tags, 3, "pc open, pc close, ph");
    assert!(i.segments[2].locked && !i.segments[0].locked);
    assert_eq!(
        i.segments[3].source,
        vec![Run::Text("A & B < C é😀".into())]
    );
    assert_eq!(load("xliff2/04-v21-crlf-bom.xlf").format, Format::Xliff2);
}

#[test]
fn xliff2_state_goes_on_segment() {
    let d = load("xliff2/01-states.xlf");
    let edit = |id: &str, state| {
        let out = d
            .save(&[Edit {
                id: id.into(),
                target: vec![Run::Text("X".into())],
                state,
            }])
            .unwrap();
        String::from_utf8(out).unwrap()
    };
    let t = edit("u2/s1", State::Draft);
    assert!(
        t.contains(r#"<segment subState="twofold:draft" id="s1" state="translated">"#),
        "{t}"
    );
    assert!(t.contains("<target>X</target>"));
    let t = edit("u7/s1", State::Confirmed);
    assert!(
        t.contains(r#"<segment id="s1" state="translated">"#),
        "tool subState dropped on state change: {t}"
    );
    let t = edit("u1/s1", State::Translated);
    assert!(t.contains("<source>New text.</source>"), "{t}");
    assert!(t.contains("<target>X</target>"), "{t}");
    assert!(t.contains(r#"<segment id="s1" state="translated">"#), "{t}");
}

#[test]
fn reads_and_writes_mqxliff() {
    use State::*;
    use twofold_core::Format;
    let d = load("mqxliff/01-statuses.mqxliff");
    assert_eq!(d.format, Format::MqXliff);
    let st: Vec<_> = d.segments.iter().map(|s| s.state).collect();
    assert_eq!(
        st,
        [New, Draft, Draft, Translated, Confirmed, Rejected, New]
    );

    let out = d
        .save(&[Edit {
            id: "2".into(),
            target: vec![Run::Text("Neu".into())],
            state: Draft,
        }])
        .unwrap();
    let t = String::from_utf8(out).unwrap();
    assert!(
        t.contains(r#"<trans-unit id="2" mq:status="Editing""#),
        "{t}"
    );
    assert!(
        t.contains(r#"<target xml:space="preserve">Neu</target>"#),
        "{t}"
    );

    let out = d
        .save(&[Edit {
            id: "7".into(),
            target: vec![Run::Text("Neu".into())],
            state: Translated,
        }])
        .unwrap();
    let t = String::from_utf8(out).unwrap();
    assert!(
        t.contains(r#"<trans-unit mq:status="ManuallyConfirmed" id="7""#),
        "status added when absent: {t}"
    );
    assert!(t.contains("<target>Neu</target>"), "{t}");

    let l = load("mqxliff/02-tags-locked.mqxliff");
    assert!(!l.segments[0].locked && l.segments[1].locked);
    assert_eq!(load("mqxliff/03-crlf-bom.mqxliff").format, Format::MqXliff);
}

#[test]
fn confirm_writes_translator_level_status_in_every_format() {
    // Every segment of every format, so a segment already in a reviewer state is covered too.
    let cases = [
        ("01-basic.xlf", r#"state="translated""#),
        ("05-locked.xlf", r#"state="translated""#),
        ("01-conf-levels.sdlxliff", r#"conf="Translated""#),
        ("xliff2/01-states.xlf", r#"state="translated""#),
        (
            "mqxliff/01-statuses.mqxliff",
            r#"mq:status="ManuallyConfirmed""#,
        ),
    ];
    let reviewer = [
        "ApprovedTranslation",
        "ApprovedSignOff",
        "Reviewer1Confirmed",
        "Reviewer2Confirmed",
        "Proofread",
        "\"final\"",
        "signed-off",
    ];
    for (file, want) in cases {
        let d = load(file);
        for seg in d.segments.iter().filter(|s| !s.locked) {
            let patches = d
                .patches(&[Edit {
                    id: seg.id.clone(),
                    target: vec![Run::Text("X".into())],
                    state: State::Confirmed,
                }])
                .unwrap();
            let written: String = patches
                .iter()
                .map(|(_, b)| String::from_utf8_lossy(b).into_owned())
                .collect();
            assert!(written.contains(want), "{file} {}: {written}", seg.id);
            for r in reviewer {
                assert!(!written.contains(r), "{file} {}: wrote {r}", seg.id);
            }
        }
    }
}

#[test]
fn mqxliff_uses_the_declared_prefix() {
    use twofold_core::Format;
    let xml = r#"<xliff xmlns="urn:oasis:names:tc:xliff:document:1.2" xmlns:m="MQXliff" version="1.2"><file source-language="eng" target-language="ger"><body>
<trans-unit id="1" m:status="Editing"><source>A</source><target>B</target></trans-unit>
<trans-unit id="2"><source>C</source></trans-unit>
</body></file></xliff>"#;
    let d = Xliff12::parse(xml.as_bytes().to_vec()).unwrap();
    assert_eq!(d.format, Format::MqXliff);
    assert_eq!(d.segments[0].state, State::Draft);
    let out = d
        .save(&[
            Edit {
                id: "1".into(),
                target: vec![Run::Text("X".into())],
                state: State::Confirmed,
            },
            Edit {
                id: "2".into(),
                target: vec![Run::Text("Y".into())],
                state: State::Translated,
            },
        ])
        .unwrap();
    let t = String::from_utf8(out).unwrap();
    assert!(
        t.contains(r#"<trans-unit id="1" m:status="ManuallyConfirmed">"#),
        "{t}"
    );
    assert!(
        t.contains(r#"<trans-unit m:status="ManuallyConfirmed" id="2">"#),
        "{t}"
    );
    assert!(!t.contains("mq:"), "{t}");
    let re = Xliff12::parse(t.into_bytes()).unwrap();
    assert_eq!(re.segments[1].state, State::Translated);
}

#[test]
fn carriage_return_in_new_text_survives() {
    let d = load("01-basic.xlf");
    let text = String::from_utf8(vec![b'a', 13, 10, b'b', 13]).unwrap();
    let out = d
        .save(&[Edit {
            id: "1".into(),
            target: vec![Run::Text(text.clone())],
            state: State::Draft,
        }])
        .unwrap();
    let t = String::from_utf8(out.clone()).unwrap();
    assert!(
        t.contains("<target state=\"needs-review-translation\">a&#13;"),
        "{t}"
    );
    let re = Xliff12::parse(out).unwrap();
    assert_eq!(re.segments[0].target, Some(vec![Run::Text(text)]));
}

#[test]
fn unbalanced_tags_are_refused_not_written() {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/synthetic/xliff12/02-nested-tags.xlf");
    let doc = Xliff12::parse(fs::read(p).unwrap()).unwrap();
    let seg = doc
        .segments
        .iter()
        .find(|s| {
            s.source.iter().any(|r| {
                matches!(
                    r,
                    Run::Tag {
                        kind: twofold_core::TagKind::Open,
                        ..
                    }
                )
            })
        })
        .unwrap();
    // Keep only the first Open tag: what a model does when it drops the closing tag.
    let open = seg
        .source
        .iter()
        .find(|r| {
            matches!(
                r,
                Run::Tag {
                    kind: twofold_core::TagKind::Open,
                    ..
                }
            )
        })
        .unwrap()
        .clone();
    let edit = [Edit {
        id: seg.id.clone(),
        target: vec![open, Run::Text("x".into())],
        state: State::Draft,
    }];
    assert!(doc.save(&edit).is_err());
}
