//! End-to-end: `cargo riir mcp` as an agent sees it, one JSON-RPC message per line.
#![cfg(unix)]

use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// Send the messages, close stdin, and return the replies by id.
fn session(dir: &Path, flags: &[&str], messages: &[Value]) -> Vec<Value> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "mcp"])
        .args(flags)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut stdin = child.stdin.take().unwrap();
    for m in messages {
        writeln!(stdin, "{m}").unwrap();
    }
    drop(stdin);
    let out = child.wait_with_output().unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        out.stderr.is_empty(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout)
        .unwrap()
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect()
}

fn init() -> Vec<Value> {
    vec![
        json!({ "jsonrpc": "2.0", "id": 0, "method": "initialize",
                "params": { "protocolVersion": "2025-06-18", "capabilities": {},
                            "clientInfo": { "name": "test", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
    ]
}

fn call(id: u64, name: &str, arguments: Value) -> Value {
    json!({ "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": name, "arguments": arguments } })
}

fn repo() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

#[test]
fn scan_plan_crates_and_audit_over_stdio() {
    let mut msgs = init();
    msgs.push(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }));
    msgs.push(call(2, "scan", json!({ "path": "examples/wordfreq" })));
    msgs.push(call(3, "plan", json!({ "path": "examples/wordfreq" })));
    msgs.push(call(4, "crates", json!({ "names": ["express"] })));
    msgs.push(call(
        5,
        "audit",
        json!({ "path": "src", "original": "examples/wordfreq/legacy" }),
    ));
    msgs.push(call(6, "scan", json!({ "path": "does/not/exist" })));
    let replies = session(&repo(), &[], &msgs);
    assert_eq!(
        replies.len(),
        7,
        "one reply per request, none for the notification"
    );

    assert_eq!(replies[0]["result"]["protocolVersion"], "2025-06-18");
    let tools = replies[1]["result"]["tools"].as_array().unwrap();
    assert!(tools.iter().all(|t| t["name"] != "diff"));

    let scan = &replies[2]["result"];
    assert_eq!(scan["isError"], false);
    let report = &scan["structuredContent"];
    assert_eq!(report["project"], "wordfreq");
    assert!(report["verdict"]["score"].is_u64());
    assert!(report["first_targets"].is_array());
    let text: Value = serde_json::from_str(scan["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(&text, report, "the text block carries the same JSON");

    let plan = replies[3]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(plan.starts_with('#'), "{plan}");

    let crates = &replies[4]["result"]["structuredContent"]["results"][0];
    assert!(crates["matches"].to_string().contains("axum"));

    let audit = &replies[5]["result"]["structuredContent"];
    assert_eq!(audit["unsafe_outside_ffi"], 0);
    assert_eq!(audit["original"]["code"], 0);
    assert!(audit["score"].as_u64().unwrap() >= 75);

    assert_eq!(replies[6]["result"]["isError"], true);
}

#[test]
fn a_large_scan_fits_one_result_unless_units_are_asked_for() {
    let dir = std::env::temp_dir().join(format!("riir-mcp-fit-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    for i in 0..60 {
        std::fs::write(
            dir.join(format!("module_{i:02}.py")),
            "def f():\n    return 1\n",
        )
        .unwrap();
    }
    let mut msgs = init();
    msgs.push(call(1, "scan", json!({})));
    msgs.push(call(2, "scan", json!({ "max_units": 60 })));
    let replies = session(&dir, &["--max-output", "8000"], &msgs);

    let fitted = &replies[1]["result"];
    let text = fitted["content"][0]["text"].as_str().unwrap();
    assert!(text.len() <= 8000, "{}", text.len());
    let report = &fitted["structuredContent"];
    let listed = report["units"].as_array().unwrap().len();
    assert!(listed > 0 && listed < 60, "{listed}");
    assert_eq!(report["units_omitted"], 60 - listed);

    // Asked for by number: all of them, in pages as before.
    let paged = &replies[2]["result"];
    assert!(paged.get("structuredContent").is_none());
    let page = paged["content"][0]["text"].as_str().unwrap();
    assert!(page.contains("\"offset\": 8000"), "{page}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn diff_runs_the_contract_only_when_allowed() {
    let dir = std::env::temp_dir().join(format!("riir-mcp-diff-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "one\n").unwrap();
    std::fs::write(dir.join("corpus/b.txt"), "two\n").unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = \"cat {}\"\nnew = \"sed s/two/2/ {}\"\ninputs = [\"corpus\"]\nruns = 1\n",
    )
    .unwrap();

    let mut msgs = init();
    msgs.push(call(1, "diff", json!({})));
    let replies = session(&dir, &[], &msgs);
    assert_eq!(replies[1]["result"]["isError"], true);
    assert!(!dir.join(".riir").exists());

    let mut msgs = init();
    msgs.push(call(1, "diff", json!({ "record": true })));
    msgs.push(call(2, "status", json!({})));
    let replies = session(&dir, &["--allow-diff"], &msgs);
    let diff = &replies[1]["result"]["structuredContent"];
    assert_eq!(diff["passed"], false, "{diff}");
    assert_eq!(diff["total"], 2);
    assert_eq!(diff["failed"], 1);
    let cases = diff["cases"].as_array().unwrap();
    assert_eq!(cases.len(), 1, "matching cases are left out");
    assert!(cases[0]["input"].as_str().unwrap().ends_with("b.txt"));
    assert!(
        diff["recorded"]
            .as_str()
            .unwrap()
            .ends_with("history.jsonl")
    );

    let status = &replies[2]["result"]["structuredContent"];
    assert_eq!(status["runs_recorded"], 1);
    assert_eq!(status["latest"]["failed"], 1);

    // Part of the contract: no difference is not a pass, and it does not enter the history.
    let mut msgs = init();
    msgs.push(call(1, "diff", json!({ "cases": ["*a.txt"] })));
    msgs.push(call(
        2,
        "diff",
        json!({ "cases": ["*a.txt"], "record": true }),
    ));
    msgs.push(call(3, "diff", json!({ "failed": true })));
    let replies = session(&dir, &["--allow-diff"], &msgs);
    let part = &replies[1]["result"]["structuredContent"];
    assert_eq!(
        (&part["failed"], &part["passed"]),
        (&json!(0), &json!(false)),
        "{part}"
    );
    assert_eq!(part["partial"]["not_run"], 1, "{part}");
    assert_eq!(replies[2]["result"]["isError"], true);
    let failed = &replies[3]["result"]["structuredContent"];
    assert_eq!(
        (&failed["failed"], &failed["partial"]["ran"]),
        (&json!(1), &json!(1)),
        "{failed}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn setup_prints_every_client() {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "setup"])
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    for needle in [
        "claude mcp add",
        "codex mcp add",
        ".cursor/mcp.json",
        "gemini mcp add",
        "opencode mcp add",
        "npx skills add",
    ] {
        assert!(text.contains(needle), "missing {needle}:\n{text}");
    }
    // Every JSON snippet must parse.
    for line in text.lines().map(str::trim).filter(|l| l.starts_with('{')) {
        serde_json::from_str::<Value>(line).unwrap_or_else(|e| panic!("{line}: {e}"));
    }
}

#[test]
fn setup_client_still_explains_the_diff_gate() {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "setup", "--client", "codex"])
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    assert!(out.status.success());
    let text = String::from_utf8(out.stdout).unwrap();
    assert!(text.contains("codex mcp add"), "{text}");
    assert!(text.contains("--allow-diff"), "{text}");
}

#[test]
fn diff_pages_do_not_repeat_the_contract() {
    let dir = std::env::temp_dir().join(format!("riir-mcp-pages-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    for i in 0..40 {
        std::fs::write(
            dir.join("corpus").join(format!("{i:02}.txt")),
            format!("word{i}\n"),
        )
        .unwrap();
    }
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = \"cat {}\"\nnew = \"sed s/word/WORD/ {}\"\ninputs = [\"corpus\"]\nruns = 1\n",
    )
    .unwrap();

    let mut msgs = init();
    msgs.push(call(1, "diff", json!({ "record": true, "show": 40 })));
    // The test uses ASCII inputs, so the first 1,000-byte page ends on that boundary.
    msgs.push(call(
        2,
        "diff",
        json!({ "record": true, "show": 40, "offset": 1000 }),
    ));
    let replies = session(&dir, &["--allow-diff", "--max-output", "1000"], &msgs);
    assert_eq!(replies[1]["result"]["isError"], false, "{:?}", replies[1]);
    assert_eq!(replies[2]["result"]["isError"], false, "{:?}", replies[2]);

    let history = std::fs::read_to_string(dir.join(".riir/history.jsonl")).unwrap();
    assert_eq!(
        history.lines().count(),
        1,
        "pagination re-ran diff --record:\n{history}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn scan_and_plan_take_a_profile_and_diff_takes_jobs() {
    let dir = std::env::temp_dir().join(format!("riir-mcp-profile-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("src/a.py"), "def a():\n    return 1\n").unwrap();
    std::fs::write(dir.join("src/b.py"), "import a\n").unwrap();
    std::fs::write(
        dir.join("p.csv"),
        "file,function,seconds\nsrc/a.py,a,6\nsrc/b.py,main,2\n",
    )
    .unwrap();
    for n in 0..4 {
        std::fs::write(dir.join(format!("corpus/{n}.txt")), "x\n").unwrap();
    }
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = \"cat {}\"\nnew = \"cat {}\"\ninputs = [\"corpus\"]\nruns = 1\n",
    )
    .unwrap();
    let mut msgs = init();
    msgs.push(call(1, "scan", json!({ "profile": "p.csv" })));
    msgs.push(call(2, "plan", json!({ "profile": "p.csv" })));
    msgs.push(call(3, "scan", json!({ "profile": "missing.csv" })));
    msgs.push(call(4, "scan", json!({})));
    msgs.push(call(5, "diff", json!({ "jobs": 2 })));
    msgs.push(call(6, "diff", json!({ "jobs": 0 })));
    msgs.push(call(7, "gate", json!({ "base": "HEAD", "jobs": 0 })));
    let replies = session(&dir, &["--allow-diff"], &msgs);
    let scan = &replies[1]["result"]["structuredContent"];
    assert!(scan["profile"].is_object(), "{scan}");
    let plan = replies[2]["result"]["content"][0]["text"].as_str().unwrap();
    assert!(plan.contains("## Where the time goes"), "{plan}");
    assert_eq!(replies[3]["result"]["isError"], true);
    assert!(replies[4]["result"]["structuredContent"]["profile"].is_null());
    let diff = &replies[5]["result"]["structuredContent"];
    assert_eq!(
        (&diff["total"], &diff["passed"]),
        (&json!(4), &json!(true)),
        "{diff}"
    );
    assert_eq!(diff["parallel"]["jobs"], 2, "{diff}");
    assert_eq!(replies[6]["result"]["isError"], true);
    // `gate` has the argument too.
    let none = &replies[7]["result"]["content"][0]["text"];
    assert!(none.as_str().unwrap().contains("give 1 or more"), "{none}");
    std::fs::remove_dir_all(&dir).unwrap();
}
