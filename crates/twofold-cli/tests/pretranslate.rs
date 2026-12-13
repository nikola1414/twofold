//! `twofold pretranslate` against a local mock of an OpenAI-compatible endpoint. No keys.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::PathBuf;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::{Value, json};
use twofold_core::{Run, State};

/// Answers every chat request with "DE " + the SOURCE line of the prompt (tags kept).
fn mock() -> (String, Arc<AtomicUsize>) {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = format!("http://{}/v1", l.local_addr().unwrap());
    let count = Arc::new(AtomicUsize::new(0));
    let n = count.clone();
    std::thread::spawn(move || {
        for s in l.incoming() {
            let s = s.unwrap();
            let mut r = BufReader::new(s.try_clone().unwrap());
            let (mut line, mut len) = (String::new(), 0);
            loop {
                line.clear();
                if r.read_line(&mut line).unwrap() == 0 || line.trim().is_empty() {
                    break;
                }
                if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    len = v.trim().parse().unwrap();
                }
            }
            let mut body = vec![0; len];
            r.read_exact(&mut body).unwrap();
            n.fetch_add(1, Ordering::SeqCst);
            let req: Value = serde_json::from_slice(&body).unwrap();
            let user = req["messages"][1]["content"].as_str().unwrap();
            let src = user.rsplit("SOURCE: ").next().unwrap();
            let out =
                json!({"choices": [{"message": {"content": format!("DE {src}")}}]}).to_string();
            let _ = write!(
                &s,
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{out}",
                out.len()
            );
        }
    });
    (addr, count)
}

fn twofold(args: &[&str]) -> (Option<i32>, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_twofold"))
        .args(args)
        .env_remove("TWOFOLD_API_KEY")
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8(out.stdout).unwrap(),
        String::from_utf8(out.stderr).unwrap(),
    )
}

#[test]
fn pretranslate_writes_drafts_with_tags() {
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/synthetic/xliff12/02-nested-tags.xlf");
    let src_s = src.to_str().unwrap();
    let dir = std::env::temp_dir().join(format!("twofold-pretranslate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("out.xlf");
    let out_s = out.to_str().unwrap();
    let (endpoint, count) = mock();

    // Dry run: the estimate, and no request at all.
    let (code, _, err) = twofold(&[
        "pretranslate",
        src_s,
        "--provider",
        "openai:test",
        "--endpoint",
        &endpoint,
        "--dry-run",
    ]);
    assert_eq!(code, Some(0), "{err}");
    assert!(
        err.starts_with("estimate: 1 segment(s) to openai:test (sends text out of this machine)"),
        "{err}"
    );
    assert_eq!(count.load(Ordering::SeqCst), 0);

    // Real run: estimate first, then one request for the one new segment.
    let (code, stdout, err) = twofold(&[
        "pretranslate",
        src_s,
        "--provider",
        "openai:test",
        "--endpoint",
        &endpoint,
        "--out",
        out_s,
    ]);
    assert_eq!(code, Some(0), "{err}");
    assert!(err.starts_with("estimate: "), "{err}");
    assert_eq!(count.load(Ordering::SeqCst), 1);
    assert!(stdout.contains("1 draft(s) written"), "{stdout}");
    assert!(stdout.contains("0 QA blocker(s)"), "{stdout}");

    let doc = twofold_xliff::Xliff12::parse(std::fs::read(&out).unwrap()).unwrap();
    let orig = twofold_xliff::Xliff12::parse(std::fs::read(&src).unwrap()).unwrap();
    for (a, b) in doc.segments.iter().zip(&orig.segments) {
        if b.id == "3" {
            let t = a.target.as_ref().unwrap();
            assert_eq!(twofold_qa::text(t), "DE Text with  and italic.");
            assert_eq!(
                t.iter().filter(|r| matches!(r, Run::Tag { .. })).count(),
                2,
                "tags kept"
            );
            assert_eq!(a.state, State::Draft, "agent output is draft only");
        } else {
            assert_eq!(a.target, b.target);
            assert_eq!(a.state, b.state);
        }
    }

    // The source file is never the output.
    let (code, _, _) = twofold(&[
        "pretranslate",
        src_s,
        "--provider",
        "openai:test",
        "--out",
        src_s,
    ]);
    assert_eq!(code, Some(2));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn pretranslate_package_writes_sdlrpx() {
    let src =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/synthetic/pkg/sample.sdlppx");
    let dir = std::env::temp_dir().join(format!("twofold-pretranslate-pkg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let out = dir.join("return.sdlrpx");
    let (endpoint, count) = mock();
    let (code, stdout, err) = twofold(&[
        "pretranslate",
        src.to_str().unwrap(),
        "--provider",
        "openai:test",
        "--endpoint",
        &endpoint,
        "--out",
        out.to_str().unwrap(),
    ]);
    assert_eq!(code, Some(0), "{err}");
    assert!(err.starts_with("estimate: "), "{err}");
    let sent = count.load(Ordering::SeqCst);
    assert!(sent > 0);
    assert!(
        stdout.contains(&format!("{sent} draft(s) written")),
        "{stdout}"
    );

    let mut a = twofold_pkg::Package::open(&src).unwrap();
    let mut b = twofold_pkg::Package::open(&out).unwrap();
    assert_eq!(a.names(), b.names());
    let mut drafted = 0;
    for name in a.names() {
        let (x, y) = (a.read(&name).unwrap(), b.read(&name).unwrap());
        if !name.ends_with(".sdlxliff") || x == y {
            assert_eq!(x, y, "{name} must be byte-identical");
            continue;
        }
        let (old, new) = (
            twofold_xliff::Xliff12::parse(x).unwrap(),
            twofold_xliff::Xliff12::parse(y).unwrap(),
        );
        for (o, n) in old.segments.iter().zip(&new.segments) {
            if o.state == State::New {
                assert_eq!(n.state, State::Draft, "{name} {}", o.id);
                assert!(twofold_qa::text(n.target.as_ref().unwrap()).starts_with("DE "));
                drafted += 1;
            } else {
                assert_eq!(
                    (&o.target, o.state),
                    (&n.target, n.state),
                    "{name} {}",
                    o.id
                );
            }
        }
    }
    assert_eq!(drafted, sent);
    std::fs::remove_dir_all(&dir).unwrap();
}
