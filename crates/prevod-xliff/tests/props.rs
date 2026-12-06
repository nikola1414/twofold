//! Property tests (architecture 7.3): random tagged text written into a real
//! file of every format reads back identically, and the parser never panics.

use std::fs;
use std::path::PathBuf;

use prevod_core::{RichText, Run, State, TagKind};
use prevod_xliff::{Edit, Xliff12};
use proptest::prelude::*;

#[derive(Debug, Clone)]
enum Node {
    Text(String),
    /// Standalone placeholder `<x id="n"/>`.
    X(u32),
    /// Opaque code `<ph id="n">{0}</ph>`.
    Ph(u32),
    /// Paired `<g id="n">...</g>`.
    G(u32, Vec<Node>),
}

fn node() -> impl Strategy<Value = Node> {
    // Text includes XML specials, accents, CJK, astral chars, tab and newline.
    // ponytail: no \r; XML line-end normalization is out of scope for this property.
    let leaf = prop_oneof![
        3 => "[a-zA-Z0-9 &<>\"'.,;é中😀\t\n-]{0,12}".prop_map(Node::Text),
        1 => (1u32..50).prop_map(Node::X),
        1 => (1u32..50).prop_map(Node::Ph),
    ];
    leaf.prop_recursive(3, 24, 4, |inner| {
        (1u32..50, prop::collection::vec(inner, 0..4)).prop_map(|(id, kids)| Node::G(id, kids))
    })
}

fn tag(kind: TagKind, id: &str, xml: String) -> Run {
    Run::Tag {
        id: id.into(),
        kind,
        original_xml: xml.into_bytes(),
    }
}

fn flatten(nodes: &[Node], out: &mut RichText) {
    for n in nodes {
        match n {
            Node::Text(t) => out.push(Run::Text(t.clone())),
            Node::X(id) => out.push(tag(
                TagKind::Standalone,
                &id.to_string(),
                format!(r#"<x id="{id}"/>"#),
            )),
            Node::Ph(id) => out.push(tag(
                TagKind::Standalone,
                &id.to_string(),
                format!(r#"<ph id="{id}">{{0}}</ph>"#),
            )),
            Node::G(id, kids) => {
                out.push(tag(
                    TagKind::Open,
                    &id.to_string(),
                    format!(r#"<g id="{id}">"#),
                ));
                flatten(kids, out);
                out.push(tag(TagKind::Close, "", "</g>".into()));
            }
        }
    }
}

/// The reader merges adjacent text and never yields empty text runs.
fn normalize(rt: RichText) -> RichText {
    let mut out: RichText = Vec::new();
    for r in rt {
        match (out.last_mut(), r) {
            (_, Run::Text(t)) if t.is_empty() => {}
            (Some(Run::Text(prev)), Run::Text(t)) => prev.push_str(&t),
            (_, r) => out.push(r),
        }
    }
    out
}

fn corpus(rel: &str) -> Vec<u8> {
    fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../corpus/synthetic")
            .join(rel),
    )
    .unwrap()
}

/// (file, segment id): one translated and one empty/missing target per format.
const TARGETS: [(&str, &str); 8] = [
    ("xliff12/01-basic.xlf", "1"),
    ("xliff12/04-missing-targets.xlf", "1"),
    ("sdlxliff/01-conf-levels.sdlxliff", "2"),
    ("sdlxliff/02-multi-segment.sdlxliff", "2"),
    ("xliff2/01-states.xlf", "u2/s1"),
    ("xliff2/01-states.xlf", "u1/s1"),
    ("mqxliff/01-statuses.mqxliff", "2"),
    ("mqxliff/01-statuses.mqxliff", "7"),
];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn tagged_text_round_trips_in_every_format(nodes in prop::collection::vec(node(), 0..6)) {
        let mut target = Vec::new();
        flatten(&nodes, &mut target);
        let want = normalize(target.clone());
        for (file, id) in TARGETS {
            let doc = Xliff12::parse(corpus(file)).unwrap();
            let out = doc
                .save(&[Edit { id: id.into(), target: target.clone(), state: State::Draft }])
                .unwrap();
            let re = Xliff12::parse(out).unwrap();
            prop_assert_eq!(re.segments.len(), doc.segments.len());
            for (old, new) in doc.segments.iter().zip(&re.segments) {
                if old.id == id {
                    prop_assert_eq!(new.target.as_ref(), Some(&want), "{} {}", file, id);
                    prop_assert_eq!(new.state, State::Draft);
                    let t = new.target.as_ref().unwrap();
                    let opens = t.iter().filter(|r| matches!(r, Run::Tag { kind: TagKind::Open, .. })).count();
                    let closes = t.iter().filter(|r| matches!(r, Run::Tag { kind: TagKind::Close, .. })).count();
                    prop_assert_eq!(opens, closes, "tag balance");
                } else {
                    prop_assert_eq!(&old.target, &new.target);
                    prop_assert_eq!(old.state, new.state);
                }
            }
        }
    }

    #[test]
    fn parser_never_panics_on_random_bytes(bytes in prop::collection::vec(any::<u8>(), 0..400)) {
        let _ = Xliff12::parse(bytes);
    }

    /// Damaged corpus files: never panic, and whatever still parses still round-trips byte-identically.
    #[test]
    fn damaged_files_never_panic_and_still_round_trip(
        file in prop::sample::select(vec![
            "xliff12/02-nested-tags.xlf",
            "xliff12/13-entities-cdata.xlf",
            "sdlxliff/03-tags-locked.sdlxliff",
            "xliff2/03-inline-locked.xlf",
            "mqxliff/02-tags-locked.mqxliff",
        ]),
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
        if let Ok(doc) = Xliff12::parse(bytes.clone()) {
            prop_assert_eq!(doc.save(&[]).unwrap(), bytes);
            if let Some(seg) = doc.segments.iter().find(|s| !s.locked) {
                let _ = doc.save(&[Edit { id: seg.id.clone(), target: vec![Run::Text("x".into())], state: State::Draft }]);
            }
        }
    }
}
