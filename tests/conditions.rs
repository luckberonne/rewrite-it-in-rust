//! End-to-end: the report and the history say the locale and time zone of a run, and what the
//! command line replaced of the contract.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn project(name: &str, extra: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-cond-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    std::fs::write(dir.join("in/a.txt"), "one\n").unwrap();
    std::fs::create_dir_all(dir.join("other")).unwrap();
    std::fs::write(dir.join("other/b.txt"), "two\n").unwrap();
    let contract = format!("[diff]\nold = \"cat\"\nnew = \"cat\"\ninputs = [\"in\"]\n{extra}");
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    dir
}

fn run(dir: &Path, lang: &str, args: &[&str]) -> (String, i32) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(args)
        .current_dir(dir)
        .env("LANG", lang)
        .env("TZ", "Europe/Madrid")
        .env_remove("LC_ALL")
        .env("SECRET_TOKEN", "hunter2")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned();
    (text, out.status.code().unwrap_or(-1))
}

#[test]
fn the_report_names_the_locale_it_inherited() {
    let dir = project("machine", "");
    let (text, _) = run(&dir, "es_ES.UTF-8", &["diff"]);
    assert!(
        text.contains("LC_ALL=unset LANG=es_ES.UTF-8 TZ=Europe/Madrid (from this machine)"),
        "{text}"
    );
    assert!(
        !text.contains("hunter2") && !text.contains("SECRET_TOKEN"),
        "{text}"
    );
    let (json, _) = run(&dir, "es_ES.UTF-8", &["diff", "--json"]);
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    let locale = &v["conditions"]["locale"];
    assert_eq!(locale[1]["name"], "LANG");
    assert_eq!(locale[1]["value"], "es_ES.UTF-8");
    assert_eq!(locale[0]["value"], serde_json::Value::Null);
    assert!(!json.contains("hunter2"));
    let (md, _) = run(&dir, "es_ES.UTF-8", &["diff", "--markdown"]);
    assert!(
        md.contains("locale and time zone: LC_ALL=unset LANG=es_ES.UTF-8"),
        "{md}"
    );
}

#[test]
fn a_contract_that_fixes_them_says_so_once() {
    let dir = project("fixed", "clean_env = true\n");
    let (text, _) = run(&dir, "es_ES.UTF-8", &["diff"]);
    assert!(!text.contains("locale and time zone"), "{text}");
    let (md, _) = run(&dir, "es_ES.UTF-8", &["diff", "--markdown"]);
    assert!(
        md.contains("LC_ALL=unset LANG=C TZ=UTC (fixed by the contract)"),
        "{md}"
    );
}

#[test]
fn status_does_not_draw_one_trend_across_conditions() {
    let dir = project("status", "");
    run(&dir, "C", &["diff", "--record"]);
    run(&dir, "C", &["diff", "--record"]);
    run(&dir, "es_ES.UTF-8", &["diff", "--record"]);
    run(
        &dir,
        "es_ES.UTF-8",
        &["diff", "--record", "--inputs", "other"],
    );
    let (text, _) = run(&dir, "C", &["status"]);
    assert!(text.contains("██│█│█"), "{text}");
    assert!(text.contains("conditions changed: LC_ALL=unset LANG=C TZ=Europe/Madrid → LC_ALL=unset LANG=es_ES.UTF-8"), "{text}");
    assert!(
        text.contains("inputs replaced on the command line"),
        "{text}"
    );
    let history = std::fs::read_to_string(dir.join(".riir/history.jsonl")).unwrap();
    assert!(!history.contains("hunter2"));
    assert_eq!(history.matches("\"replaced\":[\"inputs\"]").count(), 1);
}

#[test]
fn replaced_inputs_and_commands_are_marked() {
    let dir = project("replaced", "");
    let (text, _) = run(&dir, "C", &["diff", "--inputs", "other", "--new", "cat -"]);
    assert!(
        text.contains("new, inputs replaced on the command line"),
        "{text}"
    );
    let (md, _) = run(&dir, "C", &["diff", "--markdown", "--inputs", "other"]);
    assert!(md.contains("inputs replaced on the command line"), "{md}");
    // Nothing replaced, nothing said.
    let (plain, _) = run(&dir, "C", &["diff"]);
    assert!(!plain.contains("replaced on the command line"), "{plain}");
    // Without a contract the command line is all there is.
    let bare = std::env::temp_dir().join(format!("riir-cond-bare-{}", std::process::id()));
    std::fs::create_dir_all(&bare).unwrap();
    let (text, _) = run(
        &bare,
        "C",
        &[
            "diff",
            "--old",
            "cat",
            "--new",
            "cat",
            "--inputs",
            dir.join("in").to_str().unwrap(),
        ],
    );
    assert!(!text.contains("replaced on the command line"), "{text}");
}

/// With `--old` and `--new` the contract is not even read: the run must not look like one of it.
#[test]
fn both_commands_on_the_line_leave_the_contract_unread() {
    let dir = project("unread", "");
    let (text, _) = run(
        &dir,
        "C",
        &["diff", "--old", "cat", "--new", "cat", "--inputs", "other"],
    );
    assert!(
        text.contains("riir.toml (not read) replaced on the command line"),
        "{text}"
    );
    let (text, _) = run(
        &dir,
        "C",
        &[
            "diff", "--record", "--old", "cat", "--new", "cat", "--inputs", "other",
        ],
    );
    assert!(text.contains("not read"), "{text}");
    let history = std::fs::read_to_string(dir.join(".riir/history.jsonl")).unwrap();
    assert!(history.contains("riir.toml (not read)"), "{history}");
}

/// Neither the trend nor the badge takes a run with looser rules, or of another port, for parity.
#[test]
fn a_run_with_looser_rules_or_another_port_is_not_parity() {
    let dir = project("loose", "");
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = \"cat\"\nnew = \"sed 's/$/ /'\"\ninputs = [\"in\"]\n",
    )
    .unwrap();
    let (text, code) = run(
        &dir,
        "C",
        &["diff", "--record", "--ignore-trailing-whitespace"],
    );
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("ignore_trailing_whitespace replaced on the command line"),
        "{text}"
    );
    let (text, _) = run(&dir, "C", &["status"]);
    assert!(
        text.contains("No recorded run is one of the contract") && !text.contains("Parity holds"),
        "{text}"
    );
    run(&dir, "C", &["diff", "--record"]);
    run(&dir, "C", &["diff", "--record", "--new", "cat"]);
    let (text, _) = run(&dir, "C", &["status"]);
    assert!(
        text.contains("Never fully matched yet") && !text.contains("Parity holds"),
        "{text}"
    );
}
