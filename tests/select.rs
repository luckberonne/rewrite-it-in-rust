//! End-to-end: running part of a contract. A partial run must never read like a full one: not in a
//! report, not in the history, not in the exit status.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn riir(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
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

fn json(dir: &Path, args: &[&str]) -> (Option<i32>, Value) {
    let out = riir(dir, &[&["diff", "--json"], args].concat());
    let report = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    (out.status.code(), report)
}

fn ran(report: &Value) -> Vec<&str> {
    let cases = report["cases"].as_array().unwrap();
    cases.iter().map(|c| c["input"].as_str().unwrap()).collect()
}

/// Four corpus files and one case. `port.sed` holds the port's bugs.
fn project(name: &str, more: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-select-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus/deep")).unwrap();
    for (file, body) in [
        ("a.txt", "one\n"),
        ("b.txt", "two\n"),
        ("c.txt", "three\n"),
        ("deep/d.txt", "four\n"),
    ] {
        std::fs::write(dir.join("corpus").join(file), body).unwrap();
    }
    std::fs::write(dir.join("port.sed"), "").unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        format!(
            r#"
[diff]
old = "cat {{}}"
new = "sed -f port.sed {{}}"
inputs = ["corpus"]
runs = 1

[[diff.case]]
name = "reads [stdin], really?"
stdin = "corpus/a.txt"
{more}
"#
        ),
    )
    .unwrap();
    dir
}

const PARTIAL: Option<i32> = Some(3);

#[test]
fn a_filtered_run_says_so_everywhere() {
    let dir = project("filter", "");
    let (code, r) = json(&dir, &["--case", "corpus/?.txt", "--case", "*[stdin]*"]);
    assert_eq!(code, PARTIAL, "{r}");
    assert_eq!(ran(&r).len(), 4, "{r}");
    // `total` keeps counting the whole contract, so `matched == total` stays false.
    assert_eq!((&r["total"], &r["matched"]), (&5.into(), &4.into()), "{r}");
    assert_eq!(r["partial"]["ran"], 4);
    assert_eq!(r["partial"]["not_run"], 1);
    assert_eq!(r["partial"]["by"][0], "--case 'corpus/?.txt'");

    let out = riir(&dir, &["diff", "--case", "*/d.txt", "--junit", "r.xml"]);
    assert_eq!(out.status.code(), PARTIAL);
    let shown = text(&out);
    assert!(shown.contains("1 of 5 inputs"), "{shown}");
    assert!(shown.contains("4 not run"), "{shown}");
    assert!(!shown.contains("Parity holds"), "{shown}");
    let xml = std::fs::read_to_string(dir.join("r.xml")).unwrap();
    assert!(
        xml.contains("tests=\"5\" failures=\"0\" errors=\"0\" skipped=\"4\""),
        "{xml}"
    );
    assert!(xml.contains("name=\"corpus/a.txt\""), "{xml}");
    assert!(xml.contains("1 of 5 cases ran"), "{xml}");

    let out = riir(&dir, &["diff", "--case", "*/d.txt", "--markdown"]);
    assert!(String::from_utf8_lossy(&out.stderr).contains("partial run: only 1 of 5"));
    let md = String::from_utf8_lossy(&out.stdout);
    assert!(md.starts_with("### ⚠️ Partial run: 1/5 match"), "{md}");
    assert!(md.contains("1 of 5 cases ran (--case '*/d.txt')"), "{md}");

    // A filter that lets everything through is a full run.
    let (code, r) = json(&dir, &["--case", "*"]);
    assert_eq!((code, &r["partial"]), (Some(0), &Value::Null), "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_filter_that_matches_nothing_is_a_mistake() {
    let dir = project("typo", "");
    // One good pattern does not excuse the other.
    let out = riir(&dir, &["diff", "--case", "*a.txt", "--case", "corpsu/*"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    let shown = text(&out);
    assert!(shown.contains("`corpsu/*`"), "{shown}");
    assert!(shown.contains("corpus/a.txt"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn failed_runs_what_is_still_broken() {
    let dir = project("failed", "");
    // Nothing on record: everything runs.
    let (code, r) = json(&dir, &["--failed"]);
    assert_eq!((code, ran(&r).len()), (Some(0), 5), "{r}");
    assert!(
        !dir.join(".riir").exists(),
        "a run that passes leaves nothing behind"
    );

    std::fs::write(dir.join("port.sed"), "s/two/2/\ns/four/4/\n").unwrap();
    assert_eq!(json(&dir, &[]).0, Some(1));
    let (code, r) = json(&dir, &["--failed"]);
    assert_eq!(code, Some(1));
    assert_eq!(ran(&r), ["corpus/b.txt", "corpus/deep/d.txt"]);

    // One of the two fixed, and only that one run again: the other stays on the list.
    std::fs::write(dir.join("port.sed"), "s/four/4/\n").unwrap();
    assert_eq!(json(&dir, &["--failed", "--case", "*b.txt"]).0, PARTIAL);
    let (code, r) = json(&dir, &["--failed"]);
    assert_eq!((code, ran(&r)), (Some(1), vec!["corpus/deep/d.txt"]));

    // All fixed: that is not a verdict yet. The next one runs everything.
    std::fs::write(dir.join("port.sed"), "").unwrap();
    assert_eq!(json(&dir, &["--failed"]).0, PARTIAL);
    let (code, r) = json(&dir, &["--failed"]);
    assert_eq!((code, ran(&r).len()), (Some(0), 5), "{r}");

    // A broken list is an error, not an empty list.
    std::fs::write(dir.join(".riir/failed.json"), "{oops").unwrap();
    let out = riir(&dir, &["diff", "--failed"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(text(&out).contains("failed.json"), "{}", text(&out));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn failed_does_not_forget_generated_inputs() {
    let dir = project("generated", "");
    std::fs::write(
        dir.join("port.sh"),
        "text=$(cat); case $text in one|two|three|four) echo $text ;; *) echo ? ;; esac\n",
    )
    .unwrap();
    let new = ["--new", "sh port.sh"];
    let fuzz = [&new[..], &["--fuzz", "20", "--seed", "4"]].concat();
    assert_eq!(json(&dir, &fuzz).0, Some(1));
    // The corpus passes, so there is no case to pick; saying "nothing failed" would be a lie.
    let out = riir(&dir, &["diff", "--failed"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(text(&out).contains("--fuzz 20 --seed 4"), "{}", text(&out));
    // A full run without generated inputs does not clear them. A replay that passes does.
    assert_eq!(json(&dir, &[]).0, Some(0));
    assert_eq!(riir(&dir, &["diff", "--failed"]).status.code(), Some(2));
    assert_eq!(json(&dir, &["--fuzz", "20", "--seed", "4"]).0, Some(0));
    assert_eq!(json(&dir, &["--failed"]).0, Some(0));

    // With --case the inputs come from other files, so the replay needs it too.
    let case = ["--case", "corpus/a*", "--fuzz", "20", "--seed", "4"];
    let (code, r) = json(&dir, &[&new[..], &case].concat());
    assert_eq!(code, Some(1), "{r}");
    let replay = "--fuzz 20 --seed 4 --case 'corpus/a*'";
    assert_eq!(r["fuzz"]["replay"], replay, "{r}");
    assert_eq!(json(&dir, &["--fuzz", "20", "--seed", "4"]).0, Some(0));
    let out = riir(&dir, &["diff", "--failed"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(text(&out).contains(replay), "{}", text(&out));
    assert_eq!(json(&dir, &case).0, PARTIAL);
    assert_eq!(json(&dir, &["--failed"]).0, Some(0));

    let out = riir(&dir, &["diff", "--failed", "--fuzz", "5"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fail_fast_stops_at_the_first_difference() {
    let dir = project(
        "fast",
        "[[diff.accept]]\ncase = \"corpus/a.txt\"\nreason = \"on purpose\"\n",
    );
    std::fs::write(dir.join("port.sed"), "s/one/1/\ns/two/2/\ns/three/3/\n").unwrap();
    // The accepted difference does not stop it.
    let (code, r) = json(&dir, &["--fail-fast"]);
    assert_eq!(code, Some(1));
    assert_eq!(ran(&r), ["corpus/a.txt", "corpus/b.txt"]);
    assert_eq!(r["partial"]["not_run"], 3, "{r}");
    assert_eq!(r["partial"]["by"], serde_json::json!(["--fail-fast"]));
    let shown = text(&riir(&dir, &["diff", "--fail-fast", "--fuzz", "9"]));
    assert!(shown.contains("2 of 5 inputs + 9 generated"), "{shown}");
    assert!(shown.contains("0 differ, 9 not run"), "{shown}");
    riir(
        &dir,
        &["diff", "--fail-fast", "--fuzz", "9", "--junit", "r.xml"],
    );
    let xml = std::fs::read_to_string(dir.join("r.xml")).unwrap();
    assert!(!xml.contains("-0.0"), "{xml}");

    // Nothing to stop at: a full run like any other.
    std::fs::write(dir.join("port.sed"), "s/one/1/\n").unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        std::fs::read_to_string(dir.join("riir.toml"))
            .unwrap()
            .replace("stdin = \"corpus/a.txt\"", "stdin = \"corpus/b.txt\""),
    )
    .unwrap();
    let (code, r) = json(&dir, &["--fail-fast"]);
    assert_eq!((code, &r["partial"]), (Some(0), &Value::Null), "{r}");

    // It also stops among generated inputs: this port only knows the corpus.
    let known = "text=$(cat {}); case $text in one|two|three|four) echo $text ;; *) echo ? ;; esac";
    let fuzz = ["--fail-fast", "--fuzz", "30", "--seed", "4", "--new", known];
    let (code, r) = json(&dir, &fuzz);
    assert_eq!(code, Some(1));
    assert_eq!((&r["failed"], &r["fuzz"]["failed"]), (&1.into(), &1.into()));
    assert!(r["fuzz"]["not_run"].as_u64() > Some(0), "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_history_only_takes_full_runs() {
    let dir = project("record", "");
    for flags in [&["--case", "*a.txt"][..], &["--failed"], &["--fail-fast"]] {
        let args = [&["diff", "--record", "--new", "touch ran; cat"], flags].concat();
        let out = riir(&dir, &args);
        assert_eq!(out.status.code(), Some(2), "{}", text(&out));
        assert!(text(&out).contains("--record"), "{}", text(&out));
        assert!(!dir.join("ran").exists(), "refused before running anything");
    }
    assert!(!dir.join(".riir/history.jsonl").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn accept_entries_are_only_judged_by_cases_that_ran() {
    let dir = project(
        "stale",
        r#"
[[diff.accept]]
case = "corpus/b.txt"
reason = "fixed long ago"

[[diff.accept]]
case = "corpus/gone.txt"
reason = "removed"
"#,
    );
    let (_, r) = json(&dir, &["--case", "*a.txt"]);
    let stale = r["stale_accepts"].as_array().unwrap();
    assert_eq!(stale.len(), 1, "{r}");
    assert!(stale[0].as_str().unwrap().contains("gone.txt"), "{r}");
    assert_eq!(
        json(&dir, &[]).1["stale_accepts"].as_array().unwrap().len(),
        2
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// Alone, a case where both programs fail quietly proves nothing, but it is not broken either: the
/// full run has other cases to show that the commands work.
#[test]
fn a_quiet_failure_on_its_own_is_a_warning() {
    let dir = project(
        "quiet",
        "[[diff.case]]\nname = \"missing\"\nargs = \"nope.txt; exit 3\"\n",
    );
    assert_eq!(json(&dir, &[]).0, Some(0));
    let (code, r) = json(&dir, &["--case", "missing"]);
    assert_eq!(code, PARTIAL, "{r}");
    assert_eq!(
        (&r["nothing_compared"], &r["failed"]),
        (&true.into(), &0.into())
    );
    let shown = text(&riir(&dir, &["diff", "--case", "missing"]));
    assert!(shown.contains("Nothing was compared"), "{shown}");
    let md = text(&riir(&dir, &["diff", "--case", "missing", "--markdown"]));
    assert!(md.contains("Nothing was compared"), "{md}");
    assert!(!md.contains("Only exit codes"), "{md}");
    assert!(!md.contains("most matches"), "{md}");

    // Unless the contract says that the exit code is enough. The entry is not out of date.
    let contract = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    let accept = "[[diff.accept]]\ncase = \"missing\"\nreason = \"the exit code is enough\"\n";
    std::fs::write(dir.join("riir.toml"), contract + accept).unwrap();
    let (code, r) = json(&dir, &["--case", "missing"]);
    assert_eq!((code, &r["accepted"]), (PARTIAL, &1.into()), "{r}");
    assert_eq!(r["stale_accepts"], serde_json::json!([]), "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}
