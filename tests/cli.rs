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

    // The port changes, and breaks one case.
    let contract = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    let broken = contract.replace("new = \"cat {}\"", "new = \"sed s/two/2/ {}\"");
    std::fs::write(dir.join("riir.toml"), broken).unwrap();
    let out = riir(&dir, &["diff", "--record"]);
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

/// The verifier's own test: a "port" that only replays the outputs of the corpus it was shown
/// passes the corpus, and must fail on inputs nobody wrote down.
#[test]
fn fuzz_catches_a_port_that_memorized_the_corpus() {
    let dir = project(
        "trap",
        r#"
[diff]
old = "tr a-z A-Z"
new = "sh memorized.sh"
inputs = ["corpus"]
runs = 1
"#,
    );
    std::fs::write(
        dir.join("memorized.sh"),
        "case \"$(cat)\" in\n  one) echo ONE ;;\n  two) echo TWO ;;\nesac\n",
    )
    .unwrap();

    let out = riir(&dir, &["diff"]);
    assert!(
        out.status.success(),
        "the trap passes the corpus: {}",
        text(&out)
    );

    let out = riir(&dir, &["diff", "--fuzz", "40", "--seed", "7", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let fuzz = &report["fuzz"];
    assert_eq!(fuzz["seed"], 7);
    assert_eq!(fuzz["generated"], 40);
    assert!(fuzz["failed"].as_u64().unwrap() >= 30, "{fuzz}");
    assert_eq!(
        report["matched"].as_u64().unwrap(),
        2 + fuzz["matched"].as_u64().unwrap()
    );
    let failing: Vec<&serde_json::Value> = report["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["ok"] == false)
        .collect();
    let example = failing
        .iter()
        .find(|c| c["fuzz"]["saved"].is_string())
        .expect("a saved example");
    let saved = example["fuzz"]["saved"].as_str().unwrap();
    assert!(saved.starts_with(".riir/findings/fuzz-7-"), "{saved}");
    assert!(dir.join(saved).is_file());
    assert!(
        example["fuzz"]["from"]
            .as_str()
            .unwrap()
            .starts_with("corpus/")
    );

    // The same seed replays the same inputs, so the same cases fail.
    let again = riir(&dir, &["diff", "--fuzz", "40", "--seed", "7", "--json"]);
    let again: serde_json::Value = serde_json::from_slice(&again.stdout).unwrap();
    let names = |r: &serde_json::Value| -> Vec<String> {
        r["cases"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|c| c["ok"] == false)
            .map(|c| c["input"].as_str().unwrap().to_string())
            .collect()
    };
    assert_eq!(names(&report), names(&again));

    // One example of each kind of failure is saved, and as small as it gets.
    let shrunk = &example["fuzz"]["shrunk"];
    assert!(shrunk["to_bytes"].as_u64().unwrap() <= 1, "{shrunk}");
    assert_eq!(
        std::fs::read(dir.join(saved)).unwrap().len() as u64,
        shrunk["to_bytes"].as_u64().unwrap()
    );
    let kept = || {
        std::fs::read_dir(dir.join(".riir/findings"))
            .unwrap()
            .count()
    };
    assert!(kept() < failing.len(), "{} of {}", kept(), failing.len());
    let raw = riir(
        &dir,
        &[
            "diff",
            "--fuzz",
            "40",
            "--seed",
            "7",
            "--no-shrink",
            "--json",
        ],
    );
    let raw: serde_json::Value = serde_json::from_slice(&raw.stdout).unwrap();
    assert_eq!(names(&report), names(&raw));
    assert_eq!(kept(), failing.len());

    let out = riir(&dir, &["diff", "--fuzz", "5"]);
    let shown = text(&out);
    assert!(shown.contains("examples in .riir/findings/"), "{shown}");
    assert!(shown.contains("2 inputs + 5 generated"), "{shown}");
    assert!(shown.contains("replay: --fuzz 5 --seed "), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fuzz_needs_files_to_mutate() {
    let dir = project(
        "nofiles",
        "[diff]\nold = \"echo hi\"\nnew = \"echo hi\"\nruns = 1\n\n[[diff.case]]\nname = \"bare\"\n",
    );
    let out = riir(&dir, &["diff", "--fuzz", "10"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(
        text(&out).contains("--fuzz mutates corpus files"),
        "{}",
        text(&out)
    );
    let out = riir(&dir, &["diff", "--seed", "3"]);
    assert!(!out.status.success(), "--seed without --fuzz is an error");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_star_hint_goes_to_stderr_only_when_a_file_is_written() {
    let dir = project("star", "");
    std::fs::write(dir.join("a.py"), "x = 1\n").unwrap();
    let plain = riir(&dir, &["scan", ".", "--json"]);
    assert!(!text(&plain).contains("⭐"), "no file written, no hint");
    let card = riir(&dir, &["scan", ".", "--card", "card.svg"]);
    assert!(String::from_utf8_lossy(&card.stderr).contains("⭐"));
    assert!(!String::from_utf8_lossy(&card.stdout).contains("⭐"));
    let md = riir(&dir, &["plan", ".", "-o", "PLAN.md"]);
    assert!(String::from_utf8_lossy(&md.stderr).contains("⭐"));
    assert!(
        !std::fs::read_to_string(dir.join("PLAN.md"))
            .unwrap()
            .contains("⭐")
    );
}

#[test]
fn a_run_that_left_something_uncompared_is_not_parity_in_the_history() {
    let dir = project(
        "uncompared",
        r#"
[diff]
old = "cat {}; echo RIGHT > corpus/out.txt"
new = "cat {}; echo WRONG > corpus/out.txt"
inputs = ["corpus/a.txt"]
runs = 1
"#,
    );
    // A line from before runs said what they left out.
    std::fs::create_dir_all(dir.join(".riir")).unwrap();
    std::fs::write(
        dir.join(".riir/history.jsonl"),
        r#"{"time":0,"commit":null,"total":1,"matched":1,"accepted":0,"failed":0,"speedup":null,"speed":null}
"#,
    )
    .unwrap();
    let out = riir(&dir, &["status"]);
    assert!(text(&out).contains("Parity holds"), "{}", text(&out));

    let out = riir(&dir, &["diff", "--record"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        text(&out).contains("It is new in a folder of inputs"),
        "{}",
        text(&out)
    );

    let out = riir(&dir, &["status"]);
    let shown = text(&out);
    assert!(out.status.success(), "{shown}");
    assert!(!shown.contains("Parity holds"), "{shown}");
    assert!(
        shown.contains("files were written and not compared: `corpus/out.txt`"),
        "{shown}"
    );

    let out = riir(&dir, &["status", "--json", "--last", "1"]);
    let records: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(records[0]["unverified"][0].is_string(), "{records}");
}

#[test]
fn only_exit_codes_and_hidden_outputs_are_not_parity_in_the_history() {
    for (name, contract, why) in [
        (
            "quiet",
            "old = \"true {}\"\nnew = \"true {}\"",
            "only exit codes were compared",
        ),
        (
            "blind",
            "old = \"cat {}\"\nnew = \"echo x; cat {}\"\n[[diff.replace]]\npattern = \"(?s).*\"\nwith = \"\"",
            "the contract hides a whole output",
        ),
    ] {
        let dir = project(
            name,
            &format!("[diff]\ninputs = [\"corpus\"]\nruns = 1\n{contract}\n"),
        );
        let out = riir(&dir, &["diff", "--record"]);
        assert!(out.status.success(), "{}", text(&out));
        let shown = text(&riir(&dir, &["status"]));
        assert!(!shown.contains("Parity holds"), "{shown}");
        assert!(shown.contains(why), "{shown}");
    }
}

#[cfg(unix)]
#[test]
fn the_history_has_no_paths_of_this_machine() {
    let dir = project(
        "portable",
        "[diff]\nold = \"cat {}; echo a > {}.out\"\nnew = \"cat {}; echo b > {}.out\"\nruns = 1\n",
    );
    let outside = project("portable-outside", "");
    let elsewhere = outside.join("corpus/a.txt");
    for (input, named) in [
        ("corpus/a.txt", "`corpus/a.txt.out`"),
        (elsewhere.to_str().unwrap(), "`…/a.txt.out`"),
    ] {
        let out = riir(&dir, &["diff", "--record", "--inputs", input]);
        assert!(out.status.success(), "{}", text(&out));
        let history = std::fs::read_to_string(dir.join(".riir/history.jsonl")).unwrap();
        let last = history.lines().last().unwrap();
        assert!(last.contains(named), "{last}");
        let temp = std::env::temp_dir();
        assert!(!last.contains(temp.to_str().unwrap()), "{last}");
    }
}

/// Windows gives the main thread 1 MiB. Half of it here, so that Linux finds it first.
#[test]
#[cfg(unix)]
fn a_small_main_stack_is_enough() {
    let bin = env!("CARGO_BIN_EXE_cargo-riir");
    let out = std::process::Command::new("sh")
        .args(["-c", "ulimit -s 512 && exec \"$0\" diff --help", bin])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}
