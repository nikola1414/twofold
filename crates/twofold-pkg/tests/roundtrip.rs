use std::collections::HashMap;
use std::fs;
use std::io::{Cursor, Read};
use std::path::PathBuf;

use twofold_pkg::{Package, build_return, rebuild};
use zip::ZipArchive;

fn sample() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/synthetic/pkg/sample.sdlppx")
}

fn tmpdir(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("twofold-pkg-{tag}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).unwrap();
    d
}

/// For each entry: (name, local header + compressed data bytes, crc, central-directory fields).
fn raw_entries(bytes: &[u8]) -> Vec<(String, Vec<u8>, u32, String)> {
    let mut a = ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..a.len())
        .map(|i| {
            let f = a.by_index_raw(i).unwrap();
            let start = f.header_start() as usize;
            let end = (f.data_start().unwrap() + f.compressed_size()) as usize;
            let meta = format!(
                "{:?} {:?} {} {:?}",
                f.compression(),
                f.last_modified(),
                f.size(),
                f.unix_mode()
            );
            (
                f.name().unwrap().to_string(),
                bytes[start..end].to_vec(),
                f.crc32(),
                meta,
            )
        })
        .collect()
}

#[test]
fn unchanged_rebuild_keeps_every_entry_byte_identical() {
    let src = fs::read(sample()).unwrap();
    let out = rebuild(&src, &HashMap::new()).unwrap();
    assert_eq!(raw_entries(&out), raw_entries(&src));
    assert_eq!(
        out, src,
        "no-op rebuild of a gap-free zip is byte-identical"
    );
    let a = ZipArchive::new(Cursor::new(&out)).unwrap();
    assert_eq!(a.comment(), b"synthetic test package");
}

#[test]
fn changed_entry_replaced_others_raw_identical() {
    let src = fs::read(sample()).unwrap();
    let name = "de-DE/02-multi-segment.sdlxliff";
    let new = b"<new content/>".to_vec();
    let changed = HashMap::from([(name.to_string(), new.clone())]);
    let out = rebuild(&src, &changed).unwrap();

    let before = raw_entries(&src);
    let after = raw_entries(&out);
    assert_eq!(
        before.iter().map(|e| &e.0).collect::<Vec<_>>(),
        after.iter().map(|e| &e.0).collect::<Vec<_>>(),
        "entry order kept"
    );
    for (b, a) in before.iter().zip(&after) {
        if b.0 == name {
            assert_ne!(b.1, a.1);
        } else {
            assert_eq!(b, a, "{} changed", b.0);
        }
    }
    let mut z = ZipArchive::new(Cursor::new(&out)).unwrap();
    let mut got = Vec::new();
    z.by_name(name).unwrap().read_to_end(&mut got).unwrap();
    assert_eq!(got, new);
}

#[test]
fn unknown_changed_entry_is_an_error() {
    let src = fs::read(sample()).unwrap();
    let changed = HashMap::from([("nope.sdlxliff".to_string(), vec![])]);
    assert!(rebuild(&src, &changed).is_err());
}

#[test]
fn package_read_and_extract() {
    let mut p = Package::open(&sample()).unwrap();
    assert_eq!(p.sdlxliff_names().len(), 4);
    let x = p.read("de-DE/01-conf-levels.sdlxliff").unwrap();
    let corpus = sample().with_file_name("../sdlxliff/01-conf-levels.sdlxliff");
    assert_eq!(x, fs::read(corpus).unwrap());
    let d = tmpdir("extract");
    p.extract(&d).unwrap();
    assert!(d.join("de-DE/Glossar \u{fc}bersicht.txt").exists());
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn build_return_backs_up_existing_dest_and_never_touches_source() {
    let d = tmpdir("build");
    let src = d.join("job.sdlppx");
    fs::copy(sample(), &src).unwrap();
    let src_bytes = fs::read(&src).unwrap();
    let dest = d.join("job.sdlrpx");
    let changed = HashMap::from([("en-US/readme.txt".to_string(), b"v1".to_vec())]);

    assert_eq!(build_return(&src, &dest, &changed).unwrap(), None);
    let first = fs::read(&dest).unwrap();

    let changed = HashMap::from([("en-US/readme.txt".to_string(), b"v2".to_vec())]);
    let bak = build_return(&src, &dest, &changed)
        .unwrap()
        .expect("backup made");
    assert_eq!(fs::read(&bak).unwrap(), first);
    assert_ne!(fs::read(&dest).unwrap(), first);
    assert_eq!(fs::read(&src).unwrap(), src_bytes, "source untouched");
    assert!(build_return(&src, &src, &changed).is_err());
    assert_eq!(fs::read(&src).unwrap(), src_bytes);

    // A failed build leaves dest as it was and no temp file behind.
    let bad = HashMap::from([("missing".to_string(), vec![])]);
    let dest_before = fs::read(&dest).unwrap();
    assert!(build_return(&src, &dest, &bad).is_err());
    assert_eq!(fs::read(&dest).unwrap(), dest_before);
    assert!(!d.join("job.sdlrpx.tmp").exists());
    fs::remove_dir_all(&d).unwrap();
}

#[test]
fn entries_with_data_descriptors() {
    use std::io::Write;
    use zip::write::{SimpleFileOptions, ZipWriter};
    // A streaming writer cannot seek back, so it writes sizes in data descriptors.
    let mut w = ZipWriter::new_stream(Vec::new());
    let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, body) in [("a.sdlxliff", "first file"), ("b.txt", "second file")] {
        w.start_file(name, opts).unwrap();
        w.write_all(body.as_bytes()).unwrap();
    }
    let src = w.finish().unwrap().into_inner();
    let flags = u16::from_le_bytes([src[6], src[7]]);
    assert_ne!(flags & 8, 0, "test zip should use data descriptors");

    assert_eq!(rebuild(&src, &HashMap::new()).unwrap(), src);

    let changed = HashMap::from([("a.sdlxliff".to_string(), b"replaced".to_vec())]);
    let out = rebuild(&src, &changed).unwrap();
    let mut z = ZipArchive::new(Cursor::new(&out)).unwrap();
    for (name, want) in [("a.sdlxliff", "replaced"), ("b.txt", "second file")] {
        let mut got = String::new();
        z.by_name(name).unwrap().read_to_string(&mut got).unwrap();
        assert_eq!(got, want);
    }
    let (before, after) = (raw_entries(&src), raw_entries(&out));
    assert_eq!(
        before[1], after[1],
        "unchanged entry with descriptor kept byte-identical"
    );
}
