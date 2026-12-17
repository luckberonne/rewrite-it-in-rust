//! End-to-end: a riir.toml contract, `diff --record`, then `status`.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn riir(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("riir")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn project(name: &str, contract: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-cli-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "one\n").unwrap();
    std::fs::write(dir.join("corpus/b.txt"), "two\n").unwrap();
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    dir
}

#[test]
fn contract_record_and_status() {
    let dir = project(
        "status",
        r#"
[diff]
old = "cat {}"
new = "cat {}"
inputs = ["corpus"]
runs = 1

[[diff.case]]
name = "stdin"
stdin = "corpus/a.txt"
"#,
    );
    let out = riir(&dir, &["diff", "--record"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("3 match"), "{}", text(&out));
    assert!(dir.join(".riir/history.jsonl").is_file());

    // The command line overrides the contract: this port breaks one case.
    let out = riir(&dir, &["diff", "--new", "sed s/two/2/ {}", "--record"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));

    let out = riir(&dir, &["status"]);
    assert!(out.status.success(), "{}", text(&out));
    let shown = text(&out);
    assert!(shown.contains("2 recorded run(s)"), "{shown}");
    assert!(shown.contains("3/3 → 2/3 match"), "{shown}");
    assert!(shown.contains("Parity broke at"), "{shown}");

    let out = riir(&dir, &["status", "--json", "--last", "1"]);
    let records: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(records.as_array().unwrap().len(), 1);
    assert_eq!(records[0]["failed"], 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn contract_paths_start_at_its_directory() {
    let dir = project(
        "config",
        r#"
[diff]
old = "cat {}"
new = "tr a-z A-Z < {}"
inputs = ["corpus"]
runs = 1

[[diff.accept]]
case = "corpus/a.txt"
reason = "upper case on purpose"

[[diff.accept]]
case = "corpus/b.txt"
reason = "upper case on purpose"
"#,
    );
    let config = dir.join("riir.toml");
    let out = riir(
        &std::env::temp_dir(),
        &["diff", "--config", config.to_str().unwrap(), "--markdown"],
    );
    assert!(out.status.success(), "{}", text(&out));
    let md = String::from_utf8_lossy(&out.stdout);
    assert!(md.contains("0/2 match · 2 accepted · 0 differ"), "{md}");
    assert!(md.contains("upper case on purpose"), "{md}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn diff_needs_commands() {
    let dir = std::env::temp_dir().join(format!("riir-cli-empty-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let out = riir(&dir, &["diff", "--old", "cat"]);
    assert!(!out.status.success());
    assert!(
        text(&out).contains("give --old and --new"),
        "{}",
        text(&out)
    );
    let out = riir(&dir, &["status"]);
    assert!(text(&out).contains("diff --record"), "{}", text(&out));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bad_contracts_say_what_is_wrong() {
    let dir = project(
        "typo",
        "[diff]\nold = \"cat\"\nnew = \"cat\"\ninptus = [\"corpus\"]\n",
    );
    let out = riir(&dir, &["diff"]);
    assert!(!out.status.success());
    let shown = text(&out);
    assert!(
        shown.contains("riir.toml") && shown.contains("inptus"),
        "{shown}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
