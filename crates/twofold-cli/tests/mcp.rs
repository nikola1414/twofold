//! Drives `twofold mcp` over stdio like an MCP client: newline-delimited JSON-RPC.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{Value, json};

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    next: u64,
}

impl Client {
    fn start() -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_twofold"))
            .arg("mcp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .unwrap();
        let stdin = child.stdin.take().unwrap();
        let stdout = BufReader::new(child.stdout.take().unwrap());
        let mut c = Client {
            child,
            stdin,
            stdout,
            next: 1,
        };
        let init = c.request(
            "initialize",
            json!({
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": {"name": "test", "version": "1"}
            }),
        );
        assert!(
            init["result"]["capabilities"]["tools"].is_object(),
            "{init}"
        );
        c.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        c
    }

    fn send(&mut self, v: Value) {
        writeln!(self.stdin, "{v}").unwrap();
        self.stdin.flush().unwrap();
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        let id = self.next;
        self.next += 1;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let mut line = String::new();
            assert!(
                self.stdout.read_line(&mut line).unwrap() > 0,
                "server closed"
            );
            let v: Value = serde_json::from_str(&line).unwrap();
            if v["id"] == json!(id) {
                return v;
            }
        }
    }

    /// Calls a tool; returns (is_error, text).
    fn call(&mut self, name: &str, args: Value) -> (bool, String) {
        let r = self.request("tools/call", json!({"name": name, "arguments": args}));
        let res = &r["result"];
        let text = res["content"][0]["text"]
            .as_str()
            .unwrap_or_default()
            .to_string();
        (res["isError"].as_bool().unwrap_or(false), text)
    }

    fn ok(&mut self, name: &str, args: Value) -> Value {
        let (err, text) = self.call(name, args);
        assert!(!err, "{name}: {text}");
        serde_json::from_str(&text).unwrap()
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn corpus(name: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../corpus/synthetic/xliff12")
        .join(name)
}

#[test]
fn exactly_seven_tools_and_two_resources() {
    let mut c = Client::start();
    let tools = c.request("tools/list", json!({}));
    let mut names: Vec<&str> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .collect();
    names.sort();
    assert_eq!(
        names,
        [
            "export",
            "project_open",
            "qa_run",
            "segments_query",
            "segments_write",
            "tm_lookup",
            "undo"
        ]
    );
    let res = c.request("resources/list", json!({}));
    let uris: Vec<&str> = res["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["uri"].as_str().unwrap())
        .collect();
    assert_eq!(uris, ["twofold://project/summary", "twofold://styleguide"]);
}

#[test]
fn open_query_write_qa_undo_export() {
    let dir = std::env::temp_dir().join(format!("twofold-mcp-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src = corpus("02-nested-tags.xlf");
    let mut c = Client::start();

    let sum = c.ok("project_open", json!({"path": src}));
    assert_eq!(sum["segments"], 3);
    let read = c.request(
        "resources/read",
        json!({"uri": "twofold://project/summary"}),
    );
    assert!(
        read["result"]["contents"][0]["text"]
            .as_str()
            .unwrap()
            .contains("\"segments\": 3")
    );

    // Unchanged export is byte-identical.
    let same = dir.join("same.xlf");
    c.ok("export", json!({"dest": same}));
    assert!(
        std::fs::read(&same).unwrap() == std::fs::read(&src).unwrap(),
        "unchanged export must be byte-identical"
    );

    let q = c.ok("segments_query", json!({"filter": {"state": "new"}}));
    assert_eq!(q["total"], 1);
    let seg = &q["segments"][0];
    assert_eq!(seg["id"], "3");
    assert_eq!(seg["source"], "Text with {5/} and {6/}italic.");

    let w = c.ok(
        "segments_write",
        json!({"tx": [{"id": "3", "target": "Tekst sa {5/} i {6/}kurzivom."}]}),
    );
    assert_eq!(w["state"], "draft");
    let tx = w["tx_id"].as_u64().unwrap();
    let drafts = c.ok("segments_query", json!({"filter": {"state": "draft"}}));
    assert_eq!(
        drafts["segments"][0]["target"],
        "Tekst sa {5/} i {6/}kurzivom."
    );
    assert_eq!(
        c.ok("segments_query", json!({"filter": {"state": "confirmed"}}))["total"],
        0
    );

    // A missing tag is a blocker: export refuses, force writes anyway.
    let bad = c.ok(
        "segments_write",
        json!({"tx": [{"id": "1", "target": "Kliknite sada."}]}),
    );
    assert!(bad["issues"].to_string().contains("blocker"), "{bad}");
    let qa = c.ok("qa_run", json!({}));
    assert!(qa["blockers"].as_u64().unwrap() > 0);
    let (err, msg) = c.call("export", json!({"dest": dir.join("x.xlf")}));
    assert!(err && msg.contains("refused"), "{msg}");
    c.ok("undo", json!({"tx_id": bad["tx_id"]}));
    assert_eq!(c.ok("qa_run", json!({}))["blockers"], 0);

    // Undo of the first write brings segment 3 back to new; write it again and export.
    c.ok("undo", json!({"tx_id": tx}));
    assert_eq!(
        c.ok("segments_query", json!({"filter": {"state": "new"}}))["total"],
        1
    );
    c.ok(
        "segments_write",
        json!({"tx": [{"id": "3", "target": "Tekst sa {5/} i {6/}kurzivom."}]}),
    );
    let out = dir.join("out.xlf");
    c.ok("export", json!({"dest": out}));
    let doc = twofold_xliff::Xliff12::parse(std::fs::read(&out).unwrap()).unwrap();
    let s3 = doc.segments.iter().find(|s| s.id == "3").unwrap();
    assert_ne!(s3.state, twofold_core::State::Confirmed);
    let text = String::from_utf8(std::fs::read(&out).unwrap()).unwrap();
    assert!(
        text.contains(
            r#"Tekst sa <ph id="5">{0}</ph> i <it id="6" pos="open">&lt;i&gt;</it>kurzivom."#
        ),
        "{text}"
    );
    // Segments the agent did not touch keep their bytes.
    let orig = String::from_utf8(std::fs::read(&src).unwrap()).unwrap();
    let unit1 = &orig
        [orig.find("<trans-unit id=\"1\">").unwrap()..orig.find("<trans-unit id=\"3\">").unwrap()];
    assert!(text.contains(unit1));

    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn agent_cannot_touch_locked_or_confirmed() {
    let mut c = Client::start();
    c.ok("project_open", json!({"path": corpus("05-locked.xlf")}));
    // Unit 2 is locked; the whole transaction fails, so unit 3 stays untouched too.
    let (err, msg) = c.call(
        "segments_write",
        json!({"tx": [{"id": "3", "target": "Normalan."}, {"id": "2", "target": "x"}]}),
    );
    assert!(err && msg.contains("nothing written"), "{msg}");
    assert_eq!(
        c.ok("segments_query", json!({"filter": {"state": "draft"}}))["total"],
        0
    );
}

#[test]
fn package_open_write_export_sdlrpx() {
    let dir = std::env::temp_dir().join(format!("twofold-mcp-pkg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let src =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../corpus/synthetic/pkg/sample.sdlppx");
    let mut c = Client::start();

    let sum = c.ok("project_open", json!({"path": src}));
    assert_eq!(sum["package"], true);
    assert_eq!(sum["files"].as_array().unwrap().len(), 4);
    assert_eq!(sum["files"][0]["name"], "de-DE/01-conf-levels.sdlxliff");

    // Package ids are <file number>:<id>.
    let q = c.ok(
        "segments_query",
        json!({"filter": {"text": "Not translated."}}),
    );
    assert_eq!(q["segments"][0]["id"], "1:1");
    let w = c.ok(
        "segments_write",
        json!({"tx": [{"id": "1:1", "target": "Nicht uebersetzt."}]}),
    );
    assert_eq!(w["state"], "draft");
    assert_eq!(
        c.ok(
            "segments_query",
            json!({"filter": {"state": "confirmed", "text": "Nicht"}})
        )["total"],
        0
    );

    let out = dir.join("sample.sdlrpx");
    let e = c.ok("export", json!({"dest": out}));
    assert_eq!(e["changed_segments"], 1);

    // Every entry but the edited file is byte-identical; the edited one has the draft.
    let mut before = twofold_pkg::Package::open(&src).unwrap();
    let mut after = twofold_pkg::Package::open(&out).unwrap();
    assert_eq!(before.names(), after.names());
    for name in before.names() {
        let (a, b) = (before.read(&name).unwrap(), after.read(&name).unwrap());
        if name == "de-DE/01-conf-levels.sdlxliff" {
            let text = String::from_utf8(b).unwrap();
            assert!(text.contains("Nicht uebersetzt."), "{text}");
        } else {
            assert!(a == b, "{name} changed");
        }
    }
    // The source package is never written.
    let (err, msg) = c.call("export", json!({"dest": src}));
    assert!(err && msg.contains("source"), "{msg}");

    std::fs::remove_dir_all(&dir).unwrap();
}

/// Every tool SKILL.md names in its Tools section is one the server has, and the other
/// way round; every QA code it lists is one twofold-qa can report.
#[test]
fn skill_md_matches_the_server() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let skill = std::fs::read_to_string(root.join("SKILL.md")).unwrap();
    let section = |head: &str| {
        let start = skill.find(head).unwrap_or_else(|| panic!("no {head}"));
        let rest = &skill[start + head.len()..];
        rest[..rest.find("\n## ").unwrap_or(rest.len())].to_string()
    };
    let mut named: Vec<String> = section("## Tools")
        .lines()
        .filter_map(|l| l.strip_prefix("- `"))
        .map(|l| l[..l.find('`').unwrap()].to_string())
        .collect();
    named.sort();
    let mut c = Client::start();
    let tools = c.request("tools/list", json!({}));
    let mut real: Vec<String> = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|t| t["name"].as_str().unwrap().to_string())
        .collect();
    real.sort();
    assert_eq!(named, real);

    let qa_src = std::fs::read_to_string(root.join("crates/twofold-qa/src/lib.rs")).unwrap();
    let codes = section("## QA codes");
    let listed: Vec<&str> = codes.split('`').skip(1).step_by(2).collect();
    assert!(listed.len() >= 15, "{listed:?}");
    for code in listed {
        assert!(
            qa_src.contains(&format!("\"{code}\"")),
            "SKILL.md lists unknown QA code {code}"
        );
    }
    assert!(root.join("llms.txt").exists());
    assert!(root.join("crates/twofold-mcp/tags.gbnf").exists());
}
