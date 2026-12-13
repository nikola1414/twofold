//! Snapshot tests: `twofold inspect` over the corpus. Set UPDATE_SNAPSHOTS=1 to rewrite.

use std::path::PathBuf;
use std::process::Command;

#[test]
fn inspect_snapshots() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let corpus = root.join("../../corpus/synthetic/xliff12");
    let mut names: Vec<String> = std::fs::read_dir(&corpus)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .filter(|n| n.ends_with(".xlf"))
        .collect();
    names.sort();
    let mut actual = String::new();
    for name in &names {
        for args in [&["inspect", name][..], &["inspect", name, "--json"]] {
            let out = Command::new(env!("CARGO_BIN_EXE_twofold"))
                .args(args)
                .current_dir(&corpus)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{name}: {}",
                String::from_utf8_lossy(&out.stderr)
            );
            actual += &format!(
                "$ twofold {}\n{}\n",
                args.join(" "),
                String::from_utf8(out.stdout).unwrap()
            );
        }
    }
    let snap = root.join("tests/snapshots/inspect.txt");
    if std::env::var_os("UPDATE_SNAPSHOTS").is_some() {
        std::fs::write(&snap, &actual).unwrap();
    }
    let expected = std::fs::read_to_string(&snap).expect("run with UPDATE_SNAPSHOTS=1 first");
    assert_eq!(actual, expected.replace("\r\n", "\n"));
}

#[test]
fn bad_input_fails_cleanly() {
    let out = Command::new(env!("CARGO_BIN_EXE_twofold"))
        .args(["inspect", "no-such-file.xlf"])
        .output()
        .unwrap();
    assert!(!out.status.success());
    let out = Command::new(env!("CARGO_BIN_EXE_twofold"))
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
}
