use std::fs;
use std::path::PathBuf;

use prevod_core::{Run, State};
use prevod_xliff::{Edit, Xliff12};

fn corpus() -> Vec<(PathBuf, Vec<u8>)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/synthetic/xliff12");
    let mut v: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "xlf"))
        .map(|p| {
            let b = fs::read(&p).unwrap();
            (p, b)
        })
        .collect();
    v.sort();
    assert!(v.len() >= 10, "corpus missing");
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
fn editing_each_segment_changes_only_its_span() {
    for (path, bytes) in corpus() {
        let doc = Xliff12::parse(bytes.clone()).unwrap();
        // Every segment in small files; a sample in the large one.
        let step = (doc.segments.len() / 50).max(1);
        for seg in doc.segments.iter().step_by(step) {
            let mut target = seg.source.clone();
            match target.last_mut() {
                Some(Run::Text(t)) => t.push_str(" & <edited>"),
                _ => target.push(Run::Text(" & <edited>".into())),
            }
            let out = doc
                .save(&[Edit {
                    id: seg.id.clone(),
                    target: target.clone(),
                    state: State::Draft,
                }])
                .unwrap();
            let span = seg.target_span();
            let tail = bytes.len() - span.end;
            assert_eq!(
                out[..span.start],
                bytes[..span.start],
                "{path:?} {}",
                seg.id
            );
            assert_eq!(
                out[out.len() - tail..],
                bytes[span.end..],
                "{path:?} {}",
                seg.id
            );

            let re = Xliff12::parse(out.clone()).unwrap_or_else(|e| {
                panic!(
                    "{path:?} {}: {e:?}
{}",
                    seg.id,
                    String::from_utf8_lossy(
                        &out[span.start.saturating_sub(40)..(span.end + 120).min(out.len())]
                    )
                )
            });
            let s = re.segments.iter().find(|s| s.id == seg.id).unwrap();
            assert_eq!(s.target.as_ref(), Some(&target), "{path:?} {}", seg.id);
            assert_eq!(s.state, State::Draft);
            assert_eq!(re.segments.len(), doc.segments.len());
        }
    }
}

fn load(name: &str) -> Xliff12 {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/synthetic/xliff12")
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
    ] {
        let _ = Xliff12::parse(bad.to_vec());
    }
}
