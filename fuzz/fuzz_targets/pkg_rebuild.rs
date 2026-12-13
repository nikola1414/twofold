//! Any bytes as a package: rebuild must not panic, with or without a changed entry.
//! Run: cargo +nightly fuzz run pkg_rebuild
#![no_main]

use std::collections::HashMap;

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = twofold_pkg::rebuild(data, &HashMap::new());
    let changed = HashMap::from([("a.sdlxliff".to_string(), b"x".to_vec())]);
    let _ = twofold_pkg::rebuild(data, &changed);
});
