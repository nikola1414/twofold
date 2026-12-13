//! Any bytes: parse must not panic; whatever parses must round-trip byte-identically,
//! and editing a segment must not panic. Run: cargo +nightly fuzz run xliff_parse
#![no_main]

use libfuzzer_sys::fuzz_target;
use twofold_core::{Run, State};
use twofold_xliff::{Edit, Xliff12};

fuzz_target!(|data: &[u8]| {
    if let Ok(doc) = Xliff12::parse(data.to_vec()) {
        assert_eq!(doc.save(&[]).unwrap(), data);
        if let Some(seg) = doc.segments.first() {
            let _ = doc.save(&[Edit {
                id: seg.id.clone(),
                target: vec![Run::Text("x & <y>".into())],
                state: State::Draft,
            }]);
        }
    }
});
