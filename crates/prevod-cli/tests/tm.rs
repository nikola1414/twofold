use std::path::{Path, PathBuf};
use std::process::Command;

fn prevod(data: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_prevod"))
        .args(args)
        .env("PREVOD_DATA_DIR", data)
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap() + &String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn import_lookup_export() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let data = std::env::temp_dir().join(format!("prevod-cli-tm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let tmx = root.join("corpus/synthetic/tmx/01-basic.tmx");
    let tmx = tmx.to_str().unwrap();

    let (code, out) = prevod(&data, &["tm", "import", tmx, "--name", "t"]);
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("4 entries added"), "{out}");

    let (code, out) = prevod(
        &data,
        &["tm", "lookup", "Hello world.", "--tm", "t", "--json"],
    );
    assert_eq!(code, Some(0), "{out}");
    assert!(
        out.contains("\"score\": 100") && out.contains("Hallo Welt."),
        "{out}"
    );

    // Case only: 98, plain output.
    let (_, out) = prevod(&data, &["tm", "lookup", "hello world.", "--tm", "t"]);
    assert!(out.starts_with(" 98%  Hello world."), "{out}");

    let (_, out) = prevod(&data, &["tm", "lookup", "zzz qqq", "--tm", "t"]);
    assert!(out.contains("no matches"), "{out}");

    let file = data.join("out.tmx");
    let (code, out) = prevod(
        &data,
        &["tm", "export", "--tm", "t", "-o", file.to_str().unwrap()],
    );
    assert_eq!(code, Some(0), "{out}");
    assert!(
        std::fs::read_to_string(&file)
            .unwrap()
            .contains("Hallo Welt.")
    );

    // Errors: unknown TM, bad name, bad usage.
    assert_eq!(
        prevod(&data, &["tm", "lookup", "x", "--tm", "nope"]).0,
        Some(1)
    );
    assert_eq!(
        prevod(&data, &["tm", "import", tmx, "--name", "../x"]).0,
        Some(1)
    );
    assert_eq!(prevod(&data, &["tm", "lookup", "x"]).0, Some(2));

    std::fs::remove_dir_all(&data).unwrap();
}
