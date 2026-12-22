//! End-to-end: a list of known failures gates a port that is not finished, and never calls it parity.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const LIST: &str = "riir-known.toml";

fn riir(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

/// Exit status and report.
fn diff(dir: &Path, args: &[&str]) -> (i32, String) {
    let out = riir(dir, &[&["diff"], args].concat());
    let text = [out.stdout, out.stderr].concat();
    let text = String::from_utf8_lossy(&text).into_owned();
    (out.status.code().unwrap(), text)
}

fn json(dir: &Path, args: &[&str]) -> Value {
    let out = riir(dir, &[&["diff", "--json"], args].concat());
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
}

fn list(dir: &Path) -> String {
    std::fs::read_to_string(dir.join(LIST)).unwrap()
}

/// `port.sed` holds the bugs of the port: two cases differ in a number, one in a letter.
fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-known-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    for (file, body) in [
        ("a", "one 1\n"),
        ("b", "two 1\n"),
        ("c", "tree\n"),
        ("d", "ok\n"),
    ] {
        std::fs::write(dir.join("in").join(file), body).unwrap();
    }
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = 'cat {}'\nnew = 'sed -f port.sed {}'\ninputs = ['in']\nruns = 1\n",
    )
    .unwrap();
    port(&dir, "s/1/2/;s/tree/Tree/");
    dir
}

fn port(dir: &Path, bugs: &str) {
    std::fs::write(dir.join("port.sed"), bugs).unwrap();
}

/// A project whose failures are all on the list.
fn gated(name: &str) -> PathBuf {
    let dir = project(name);
    let (code, text) = diff(&dir, &["--update-known", "--allow-new"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("3 added, 0 removed, 3 left"), "{text}");
    dir
}

#[test]
fn the_gate_works_from_the_first_day_and_is_not_parity() {
    let dir = gated("first");
    for args in [&[][..], &["--markdown"], &["--junit", "j.xml"]] {
        let (code, text) = diff(&dir, args);
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("3 known ones remain, in 2 ways"), "{text}");
        assert!(!text.contains("Parity holds"), "{text}");
        assert!(!text.contains("accepted in riir.toml"), "{text}");
    }
    let junit = std::fs::read_to_string(dir.join("j.xml")).unwrap();
    assert!(
        junit.contains("failures=\"0\" errors=\"0\" skipped=\"3\""),
        "{junit}"
    );
    assert!(
        junit.contains("known failure, in riir-known.toml: stdout: a number"),
        "{junit}"
    );
    let r = json(&dir, &[]);
    assert_eq!(
        (&r["known"], &r["failed"], &r["accepted"]),
        (&3.into(), &0.into(), &0.into())
    );

    // What breaks now is news, also under --fail-fast, which goes past the known ones.
    port(&dir, "s/1/2/;s/tree/Tree/;s/ok/no/");
    let (code, text) = diff(&dir, &["--fail-fast"]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("✗ in/d"), "{text}");
    // And comes first in --failed.
    let r = json(&dir, &["--failed"]);
    assert_eq!(r["cases"].as_array().unwrap().len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn failing_in_another_way_is_a_new_failure() {
    let dir = gated("another");
    let before = list(&dir);
    port(&dir, "s/1/2/;/tree/d");
    let (code, text) = diff(&dir, &["--update-known"]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("known to fail in another way:"), "{text}");
    assert_eq!(
        list(&dir),
        before,
        "an update without --allow-new only shrinks"
    );

    let (code, _) = diff(&dir, &["--case", "in/c", "--update-known", "--allow-new"]);
    assert_eq!(code, 3);
    assert_eq!(list(&dir).matches("\"in/c\"").count(), 1);
    assert_eq!(diff(&dir, &[]).0, 0);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_is_fixed_has_to_come_off_and_parity_comes_back() {
    let dir = gated("fixed");
    port(&dir, "s/tree/Tree/");
    let (code, text) = diff(&dir, &[]);
    assert_eq!(code, 4, "{text}");
    assert!(text.contains("in/a (it matches now), in/b"), "{text}");
    let (code, text) = diff(&dir, &["--update-known"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("0 added, 2 removed, 1 left"), "{text}");
    // Broken again: the list no longer has it.
    port(&dir, "s/1/2/;s/tree/Tree/");
    assert_eq!(diff(&dir, &[]).0, 1);

    port(&dir, "");
    let (code, text) = diff(&dir, &["--update-known"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("Parity holds"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_partial_run_says_nothing_about_the_rest() {
    let dir = gated("partial");
    port(&dir, "");
    std::fs::write(dir.join("other"), "x\n").unwrap();
    for args in [
        &["--case", "in/d", "--update-known"][..],
        &["--inputs", "other", "--update-known"],
    ] {
        let (_, text) = diff(&dir, args);
        assert!(text.contains("nothing to update"), "{text}");
        assert!(text.contains("3 of the list did not run"), "{text}");
        assert!(!text.contains("to take off"), "{text}");
    }
    let (code, _) = diff(&dir, &["--case", "in/a", "--update-known"]);
    assert_eq!(code, 3);
    assert!(!list(&dir).contains("in/a") && list(&dir).contains("in/b"));
    // A case that is gone from the contract is out of date in a full run.
    std::fs::remove_file(dir.join("in/b")).unwrap();
    assert!(diff(&dir, &[]).1.contains("in/b (no case has this name)"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn generated_inputs_are_known_by_what_they_are() {
    let dir = project("fuzz");
    let fuzz = ["--fuzz", "20", "--seed", "5"];
    diff(
        &dir,
        &[&fuzz[..], &["--update-known", "--allow-new"]].concat(),
    );
    assert!(list(&dir).contains("\"fuzz:"), "{}", list(&dir));
    assert!(!list(&dir).contains("fuzz:5:"), "{}", list(&dir));
    assert_eq!(diff(&dir, &fuzz).0, 0);
    // Without them, nobody asks to take them out.
    let before = list(&dir);
    let (code, text) = diff(&dir, &["--update-known"]);
    assert_eq!(code, 0, "{text}");
    assert_eq!(list(&dir), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn intermittent_cases_are_apart_and_a_broken_setup_is_never_known() {
    let dir = project("odd");
    std::fs::write(
        dir.join("race.sh"),
        "case $1 in *a) date +%s%N;; *) cat $1;; esac",
    )
    .unwrap();
    let race = ["--new", "sh race.sh {}", "--runs", "3"];
    diff(
        &dir,
        &[&race[..], &["--update-known", "--allow-new"]].concat(),
    );
    assert!(
        list(&dir).contains("[intermittent]\ncases = [\n    \"in/a\""),
        "{}",
        list(&dir)
    );
    let (code, text) = diff(&dir, &race);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("nobody watches them: in/a (failed this time)"),
        "{text}"
    );
    // It passes: that proves nothing.
    let (code, text) = diff(&dir, &["--new", "cat {}", "--update-known"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        list(&dir).contains("in/a") && !text.contains("Parity holds"),
        "{text}"
    );

    std::fs::remove_file(dir.join(LIST)).unwrap();
    let args = ["--new", "./not-built {}", "--update-known", "--allow-new"];
    let (code, text) = diff(&dir, &args);
    assert_eq!(code, 1, "{text}");
    assert!(
        text.contains("4 cases not listed: a command can't run"),
        "{text}"
    );
    assert!(!dir.join(LIST).exists());
    // Neither is a name with a typo taken for an empty list.
    assert_eq!(diff(&dir, &["--known", "typo.toml"]).0, 2);
    assert_eq!(diff(&dir, &["--update-known"]).0, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn accepted_is_not_known_and_the_history_does_not_call_it_parity() {
    let dir = gated("accept");
    let contract = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    let entry = "[[diff.accept]]\ncase = 'in/c'\nreason = 'agreed'\n";
    std::fs::write(dir.join("riir.toml"), contract + entry).unwrap();
    let (code, text) = diff(&dir, &[]);
    assert_eq!(code, 4, "{text}");
    assert!(text.contains("in/c (accepted in riir.toml)"), "{text}");
    let r = json(&dir, &["--update-known", "--record"]);
    assert_eq!((&r["known"], &r["accepted"]), (&2.into(), &1.into()));
    let shown = riir(&dir, &["status"]);
    let shown = String::from_utf8_lossy(&shown.stdout);
    assert!(
        shown.contains("2 of them on the list of known failures"),
        "{shown}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// When every case is on the list, no failure is left to stop the run for these.
#[test]
fn a_run_that_compares_nothing_never_passes_behind_the_list() {
    let contract = |old: &str, new: &str, more: &str| {
        format!("[diff]\nold = '{old}'\nnew = '{new}'\ninputs = ['in']\nruns = 1\n{more}")
    };
    let gate = |dir: &Path| [&["--update-known", "--allow-new"][..], &[]].map(|a| diff(dir, a));

    let dir = project("unwritten");
    let files = "[diff.files]\ncompare = ['report.csv']\n";
    let text = contract("cat {}", "echo no", files);
    std::fs::write(dir.join("riir.toml"), text).unwrap();
    for (code, text) in gate(&dir) {
        assert_eq!(code, 1, "{text}");
        assert!(text.contains("report.csv"), "{text}");
    }
    assert!(!list(&dir).contains("report.csv"), "{}", list(&dir));

    // The original can't start its work on any input. The port ends another way on one of them.
    let port = "case {} in *a) exit 2;; *) exit 1;; esac";
    let text = contract("cat {}/nope", port, "");
    std::fs::write(dir.join("riir.toml"), text).unwrap();
    for (code, text) in gate(&dir) {
        assert_eq!(code, 1, "{text}");
        assert!(text.contains("Nothing was compared"), "{text}");
    }

    // An empty port only matches where the original fails too. That one can be gated.
    let old = "case {} in *d) exit 1;; *) cat {};; esac";
    let text = contract(old, "false {}", "");
    std::fs::write(dir.join("riir.toml"), text).unwrap();
    std::fs::remove_file(dir.join(LIST)).unwrap();
    for (code, text) in gate(&dir) {
        assert_eq!(code, 0, "{text}");
        assert!(text.contains("Not parity yet"), "{text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
