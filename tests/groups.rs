//! End-to-end: failures with one cause are shown as one, under an id that lasts.
#![cfg(unix)]

use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn riir(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("diff")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn text(dir: &Path, args: &[&str]) -> String {
    String::from_utf8_lossy(&riir(dir, args).stdout).into_owned()
}

fn report(dir: &Path, args: &[&str]) -> Value {
    let out = riir(dir, &[&["--json"], args].concat());
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
}

/// How the port treats each input depends on what is in it. `line` is where the port panics.
fn port(dir: &Path, line: u32) {
    let script = format!(
        r#"case $(cat "$1") in
  *count*) echo 9;;
  *crash*) echo "
thread 'main' (77) panicked at src/main.rs:{line}:9:
index out of bounds: the len is $(wc -c < "$1") but the index is 90
note: run with RUST_BACKTRACE=1" >&2; head -c 5 "$1"; exit 101;;
  *early*) ;;
  *) cat "$1";;
esac
"#
    );
    std::fs::write(dir.join("port.sh"), script).unwrap();
}

fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-groups-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    for (file, body) in [
        ("a.txt", "10 count of many things\n"),
        ("b.txt", "11 count\n"),
        ("c.txt", "12 count of things\n"),
        ("d.txt", "a crash with some text\n"),
        ("e.txt", "a crash\n"),
        ("f.txt", "early\n"),
        ("g.txt", "fine\n"),
    ] {
        std::fs::write(dir.join("in").join(file), body).unwrap();
    }
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = 'cat {}'\nnew = 'sh port.sh {}'\ninputs = ['in']\nruns = 1\n",
    )
    .unwrap();
    port(&dir, 7);
    dir
}

#[test]
fn one_problem_is_one_group_with_its_shortest_example() {
    let dir = project("group");
    let r = report(&dir, &[]);
    let want = json!([
        { "id": "d79e2069", "how": "stdout: a number", "cases": 3, "example": "in/b.txt" },
        {
            "id": "ffdccd31",
            "how": "old: exit 0, new: exit 101 (panic in src/main.rs: index out of bounds: the len)",
            "cases": 2,
            "example": "in/e.txt"
        },
        { "id": "7b261ccd", "how": "stdout: the new one ends early", "cases": 1, "example": "in/f.txt" },
    ]);
    assert_eq!(r["groups"], want, "{:#}", r["groups"]);
    assert_eq!(r["cases"][0]["failure"]["id"], "d79e2069");
    assert!(r["cases"][6].get("failure").is_none(), "{r:#}");

    let shown = text(&dir, &["--show", "4"]);
    assert!(shown.contains("✗ 6 differ, in 3 ways"), "{shown}");
    let names: Vec<&str> = shown
        .lines()
        .filter_map(|l| l.trim().strip_prefix("✗ "))
        .collect();
    assert_eq!(names, ["in/b.txt", "in/e.txt", "in/f.txt", "in/a.txt"]);
    for line in [
        "3 cases like this · d79e2069 · stdout: a number",
        "like in/b.txt · d79e2069 · stdout: a number",
        "…2 more, each like one of these",
    ] {
        assert!(shown.contains(line), "{line}\n{shown}");
    }
    // What does not fit is still counted, problem by problem.
    let shown = text(&dir, &["--show", "1"]);
    for line in [
        "…5 more, with 2 more ways to fail",
        "2 cases · old: exit 0, new: exit 101",
        "7b261ccd · in/f.txt",
    ] {
        assert!(shown.contains(line), "{line}\n{shown}");
    }

    let md = text(&dir, &["--markdown", "--junit", "junit.xml"]);
    assert!(md.contains("**6 cases differ, in 3 ways**"), "{md}");
    assert!(
        md.contains("| 3 | `stdout: a number` | `in/b.txt` | `d79e2069` |"),
        "{md}"
    );
    let junit = std::fs::read_to_string(dir.join("junit.xml")).unwrap();
    assert!(junit.contains("6 cases differ, in 3 ways"), "{junit}");
    assert!(
        junit.contains("like in/b.txt · d79e2069 · stdout: a number"),
        "{junit}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn ids_and_order_outlive_the_run_the_machine_and_the_next_edit() {
    let dir = project("stable");
    let first = report(&dir, &[])["groups"].clone();
    assert_eq!(report(&dir, &[])["groups"], first);
    // Somebody adds a function above the bug.
    port(&dir, 412);
    assert_eq!(report(&dir, &[])["groups"], first);
    let elsewhere = project("another machine");
    assert_eq!(report(&elsewhere, &[])["groups"], first);
    for d in [dir, elsewhere] {
        let _ = std::fs::remove_dir_all(&d);
    }
}

#[test]
fn a_single_failure_and_a_pass_read_as_before() {
    let dir = project("single");
    for f in ["a", "b", "c", "d", "e"] {
        std::fs::remove_file(dir.join(format!("in/{f}.txt"))).unwrap();
    }
    let shown = text(&dir, &[]);
    assert!(shown.contains("✗ 1 differ\n"), "{shown}");
    assert!(shown.contains("     7b261ccd · stdout:"), "{shown}");
    let md = text(&dir, &["--markdown"]);
    assert!(!md.contains("| Cases |"), "{md}");

    std::fs::remove_file(dir.join("in/f.txt")).unwrap();
    assert_eq!(report(&dir, &[])["groups"], json!([]));
    let _ = std::fs::remove_dir_all(&dir);
}

/// What fails without an output to look at has a name too, and it doesn't depend on the values.
#[test]
fn failures_without_a_difference_have_a_group() {
    let dir = project("odd");
    let how = |new: &str| {
        let r = report(&dir, &["--new", new, "--runs", "2", "--timeout", "0.5"]);
        let groups = r["groups"].as_array().unwrap().clone();
        assert_eq!(groups.len(), 1, "{new}: {groups:#?}");
        assert_eq!(groups[0]["cases"], 7, "{new}");
        groups[0]["how"].as_str().unwrap().to_string()
    };
    assert_eq!(how("date +%N"), "new changes its answer between runs");
    assert_eq!(how("no-such-port"), "old: exit 0, new: can't run");
    assert_eq!(how("sleep 5"), "old: exit 0, new: timeout");
    let nothing = report(
        &dir,
        &["--old", "exit 3", "--new", "exit 3", "--inputs", "in"],
    );
    assert_eq!(
        nothing["groups"][0]["how"],
        "both programs fail without output"
    );
    // Without a contract, names start at the current directory.
    assert_eq!(nothing["groups"][0]["example"], "in/g.txt");
    let _ = std::fs::remove_dir_all(&dir);
}

/// An accepted difference is no failure, and generated inputs join the group of the case they repeat.
#[test]
fn accepted_cases_stay_out_and_generated_ones_come_in() {
    let dir = project("mixed");
    let contract = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        contract + "[[diff.accept]]\ncase = 'in/f.txt'\nreason = 'agreed'\n",
    )
    .unwrap();
    let r = report(&dir, &["--fuzz", "30", "--seed", "4"]);
    let groups = r["groups"].as_array().unwrap();
    let failing: u64 = groups.iter().map(|g| g["cases"].as_u64().unwrap()).sum();
    assert_eq!(r["failed"], failing);
    assert!(failing > 5, "{groups:#?}");
    let numbers = groups.iter().find(|g| g["id"] == "d79e2069").unwrap();
    assert!(numbers["cases"].as_u64() > Some(3), "{groups:#?}");
    let accepted = r["cases"].as_array().unwrap();
    let accepted = accepted.iter().find(|c| c["input"] == "in/f.txt").unwrap();
    assert!(accepted.get("failure").is_none(), "{accepted:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The start of an error message can come from the input: then each case is a group of its own.
#[test]
fn many_ways_to_fail_are_cut_short() {
    let dir = project("many");
    std::fs::remove_dir_all(dir.join("in")).unwrap();
    std::fs::create_dir(dir.join("in")).unwrap();
    for (a, b) in ('a'..='e').flat_map(|a| ('a'..='e').map(move |b| (a, b))) {
        std::fs::write(dir.join(format!("in/{a}{b}.txt")), format!("{a}{b}\n")).unwrap();
    }
    std::fs::write(
        dir.join("port.sh"),
        "echo \"unknown $(cat \"$1\")\" >&2; exit 2\n",
    )
    .unwrap();
    let md = text(&dir, &["--markdown", "--show", "2"]);
    assert!(md.contains("**25 cases differ, in 25 ways**"), "{md}");
    let rows = md.lines().filter(|l| l.starts_with("| 1 |")).count();
    assert_eq!(rows, 20, "{md}");
    assert!(md.contains("\n…and 5 more ways to fail\n"), "{md}");
    std::fs::remove_dir_all(dir).unwrap();
}
