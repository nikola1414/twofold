//! rebuild() must never panic on damaged or hostile zip bytes.

use std::collections::HashMap;
use std::path::PathBuf;

use proptest::prelude::*;
use twofold_pkg::rebuild;

fn sample() -> Vec<u8> {
    std::fs::read(
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/synthetic/pkg/sample.sdlppx"),
    )
    .unwrap()
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn random_bytes_never_panic(bytes in prop::collection::vec(any::<u8>(), 0..600)) {
        let _ = rebuild(&bytes, &HashMap::new());
    }

    #[test]
    fn damaged_package_never_panics(
        edits in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>(), 0u8..3), 1..8),
        change in any::<bool>(),
    ) {
        let mut bytes = sample();
        for (at, byte, op) in edits {
            let i = at.index(bytes.len() + 1);
            match op {
                0 if i < bytes.len() => bytes[i] = byte,
                1 => bytes.insert(i, byte),
                _ if i < bytes.len() => { bytes.remove(i); }
                _ => {}
            }
        }
        let changed = if change {
            HashMap::from([("de-DE/02-multi-segment.sdlxliff".to_string(), b"x".to_vec())])
        } else {
            HashMap::new()
        };
        let _ = rebuild(&bytes, &changed);
    }

    /// Damage aimed at the zip structures: offsets, lengths and counts in the end record and central directory.
    #[test]
    fn damaged_headers_never_panic(at in 0usize..200, value in any::<u32>()) {
        let mut bytes = sample();
        let eocd = bytes.len() - 22 - b"synthetic test package".len();
        let cd = u32::from_le_bytes(bytes[eocd + 16..eocd + 20].try_into().unwrap()) as usize;
        // Overwrite 4 bytes somewhere in the central directory or end record.
        let i = (cd + at).min(bytes.len() - 4);
        bytes[i..i + 4].copy_from_slice(&value.to_le_bytes());
        let changed = HashMap::from([("en-US/readme.txt".to_string(), b"y".to_vec())]);
        let _ = rebuild(&bytes, &changed);
        let _ = rebuild(&bytes, &HashMap::new());
    }
}
