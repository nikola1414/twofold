use std::path::PathBuf;
use std::process::Command;

fn qa(path: &std::path::Path, json: bool) -> (Option<i32>, String) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_twofold"));
    cmd.arg("qa").arg(path);
    if json {
        cmd.arg("--json");
    }
    let out = cmd.output().unwrap();
    (out.status.code(), String::from_utf8(out.stdout).unwrap())
}

#[test]
fn corpus_has_no_blockers() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/synthetic/xliff12");
    for e in std::fs::read_dir(dir).unwrap() {
        let p = e.unwrap().path();
        let (code, out) = qa(&p, false);
        assert_eq!(code, Some(0), "{p:?}: {out}");
    }
}

#[test]
fn blocker_fails_with_json_report() {
    let dir = std::env::temp_dir().join(format!("twofold-qa-test-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let p = dir.join("bad.xlf");
    std::fs::write(
        &p,
        r#"<xliff version="1.2"><file source-language="en" target-language="de"><body>
<trans-unit id="1"><source>Click <x id="1"/> 1,000.5 times</source><target>Klick 1.000,5 mal</target></trans-unit>
</body></file></xliff>"#,
    )
    .unwrap();
    let (code, out) = qa(&p, true);
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(code, Some(1));
    assert!(
        out.contains(r#""code": "tag-missing", "severity": "blocker""#),
        "{out}"
    );
    assert!(
        !out.contains("number-"),
        "locale formats should match: {out}"
    );
}

#[test]
fn spelling_with_user_dictionary() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/synthetic/spell");
    let out = Command::new(env!("CARGO_BIN_EXE_twofold"))
        .arg("qa")
        .arg("--dict")
        .arg(dir.join("tiny.dic"))
        .arg(dir.join("typo.xlf"))
        .output()
        .unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(0), "spelling is a warning");
    assert!(
        text.contains("segment 2: warning spelling: 'wrld'"),
        "{text}"
    );
    assert!(!text.contains("segment 1"), "{text}");
}
