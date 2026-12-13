use std::path::{Path, PathBuf};
use std::process::Command;

fn twofold(data: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_twofold"))
        .args(args)
        .env("TWOFOLD_DATA_DIR", data)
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
    let data = std::env::temp_dir().join(format!("twofold-cli-tm-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&data);
    let tmx = root.join("corpus/synthetic/tmx/01-basic.tmx");
    let tmx = tmx.to_str().unwrap();

    let (code, out) = twofold(&data, &["tm", "import", tmx, "--name", "t"]);
    assert_eq!(code, Some(0), "{out}");
    assert!(out.contains("4 entries added"), "{out}");

    let (code, out) = twofold(
        &data,
        &["tm", "lookup", "Hello world.", "--tm", "t", "--json"],
    );
    assert_eq!(code, Some(0), "{out}");
    assert!(
        out.contains("\"score\": 100") && out.contains("Hallo Welt."),
        "{out}"
    );

    // Case only: 98, plain output.
    let (_, out) = twofold(&data, &["tm", "lookup", "hello world.", "--tm", "t"]);
    assert!(out.starts_with(" 98%  Hello world."), "{out}");

    let (_, out) = twofold(&data, &["tm", "lookup", "zzz qqq", "--tm", "t"]);
    assert!(out.contains("no matches"), "{out}");

    let file = data.join("out.tmx");
    let (code, out) = twofold(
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
        twofold(&data, &["tm", "lookup", "x", "--tm", "nope"]).0,
        Some(1)
    );
    assert_eq!(
        twofold(&data, &["tm", "import", tmx, "--name", "../x"]).0,
        Some(1)
    );
    assert_eq!(twofold(&data, &["tm", "lookup", "x"]).0, Some(2));

    std::fs::remove_dir_all(&data).unwrap();
}
