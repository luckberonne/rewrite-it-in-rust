//! End-to-end: `cargo riir guard` compares the contract with its version in git.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn run(dir: &Path, program: &str, args: &[&str]) -> Output {
    Command::new(program)
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap()
}

fn git(dir: &Path, args: &[&str]) {
    let all = [
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ][..],
        args,
    ]
    .concat();
    let out = run(dir, "git", &all);
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Exit status and what was printed.
fn guard(dir: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("guard")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

const CONTRACT: &str =
    "[diff]\nold = \"cat {}\"\nnew = \"cat {}\"\ninputs = [\"corpus\"]\nfloat_tolerance = 1e-9\n";

/// A repository with one commit on `main`: the contract, three inputs, a recording.
fn repo(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-guard-e2e-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    for n in ["a", "b", "c"] {
        std::fs::write(dir.join("corpus").join(n), n).unwrap();
    }
    std::fs::write(dir.join("riir.toml"), CONTRACT).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "start"]);
    git(&dir, &["checkout", "-q", "-b", "change"]);
    dir
}

fn edit(dir: &Path, text: &str) {
    std::fs::write(dir.join("riir.toml"), text).unwrap();
}

#[test]
fn an_unchanged_or_tighter_contract_passes() {
    let dir = repo("pass");
    let (code, out) = guard(&dir, &["--base", "main"]);
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("no weaker"), "{out}");
    edit(&dir, &CONTRACT.replace("1e-9", "1e-12"));
    std::fs::write(dir.join("corpus/d"), "d").unwrap();
    assert_eq!(guard(&dir, &["--base", "main"]).0, 0);
}

#[test]
fn each_loosening_is_one_line() {
    let dir = repo("loose");
    edit(&dir, &CONTRACT.replace("1e-9", "1e-3"));
    std::fs::remove_file(dir.join("corpus/b")).unwrap();
    let (code, out) = guard(&dir, &["--base", "main"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("float_tolerance raised from 0.000000001 to 0.001"),
        "{out}"
    );
    assert!(
        out.contains("1 of 3 files are gone from `corpus`: corpus/b"),
        "{out}"
    );
    assert!(out.contains("2 changes to the contract"), "{out}");
    let (_, json) = guard(&dir, &["--base", "main", "--json"]);
    assert!(
        json.contains("\"holds\": false") && json.contains("\"kind\": \"loosened\""),
        "{json}"
    );
}

#[test]
fn base_is_where_the_branch_left_it() {
    let dir = repo("fork");
    git(&dir, &["checkout", "-q", "main"]);
    edit(&dir, &CONTRACT.replace("1e-9", "1"));
    git(&dir, &["commit", "-q", "-am", "main loosens"]);
    git(&dir, &["checkout", "-q", "change"]);
    assert_eq!(
        guard(&dir, &["--base", "main"]).0,
        0,
        "what main changed is not this branch's"
    );
}

#[test]
fn known_failures_and_recordings_are_compared_too() {
    let dir = repo("known");
    std::fs::write(
        dir.join("riir-known.toml"),
        "[[failure]]\nid = \"11111111\"\ncases = [\"corpus/a\"]\n",
    )
    .unwrap();
    std::fs::write(dir.join("r.jsonl"), "one\n").unwrap();
    edit(&dir, &format!("{CONTRACT}old_recorded = \"r.jsonl\"\n"));
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "more"]);
    git(&dir, &["checkout", "-q", "-b", "next"]);
    assert_eq!(guard(&dir, &["--base", "change"]).0, 0);
    std::fs::write(dir.join("r.jsonl"), "two\n").unwrap();
    std::fs::write(
        dir.join("riir-known.toml"),
        "[[failure]]\nid = \"11111111\"\ncases = [\"corpus/a\", \"corpus/b\"]\n",
    )
    .unwrap();
    let (code, out) = guard(&dir, &["--base", "change"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("the recording `r.jsonl` changed"), "{out}");
    assert!(out.contains("`corpus/b` is a new known failure"), "{out}");
    std::fs::remove_file(dir.join("riir-known.toml")).unwrap();
    std::fs::write(dir.join("r.jsonl"), "one\n").unwrap();
    assert_eq!(
        guard(&dir, &["--base", "change"]).0,
        0,
        "no list at all is tighter"
    );
}

#[test]
fn a_contract_in_a_folder_is_found_in_the_base() {
    let dir = repo("folder");
    std::fs::create_dir_all(dir.join("port")).unwrap();
    std::fs::write(dir.join("port/riir.toml"), CONTRACT).unwrap();
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "port"]);
    git(&dir, &["checkout", "-q", "-b", "next"]);
    std::fs::write(dir.join("port/riir.toml"), CONTRACT.replace("1e-9", "1")).unwrap();
    let (code, out) = guard(&dir, &["port", "--base", "change"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("float_tolerance"), "{out}");
}

#[test]
fn what_cannot_be_compared_is_an_error_not_a_pass() {
    let dir = repo("errors");
    let (code, out) = guard(&dir, &["--base", "nonesuch"]);
    assert_eq!(code, 2);
    assert!(out.contains("git has no `nonesuch`"), "{out}");
    // A base before the contract existed.
    git(&dir, &["checkout", "-q", "--orphan", "bare"]);
    git(&dir, &["rm", "-rfq", "."]);
    std::fs::write(dir.join("README"), "x").unwrap();
    git(&dir, &["add", "README"]);
    git(&dir, &["commit", "-q", "-m", "no contract"]);
    edit(&dir, CONTRACT);
    let (code, out) = guard(&dir, &["--base", "bare"]);
    assert_eq!(code, 2);
    assert!(out.contains("has no riir.toml"), "{out}");
    // Not a repository.
    let loose = std::env::temp_dir().join(format!("riir-guard-e2e-nogit-{}", std::process::id()));
    std::fs::create_dir_all(&loose).unwrap();
    std::fs::write(loose.join("riir.toml"), CONTRACT).unwrap();
    let (code, out) = guard(&loose, &["--base", "main"]);
    assert_eq!(code, 2, "{out}");
    assert!(out.contains("not inside a git repository"), "{out}");
    let (code, out) = guard(&loose, &["--base-file", "missing.toml"]);
    assert_eq!(code, 2, "{out}");
}

#[test]
fn a_shallow_clone_says_so() {
    let dir = repo("shallow");
    edit(&dir, &CONTRACT.replace("1e-9", "1e-10"));
    git(&dir, &["commit", "-q", "-am", "second"]);
    let clone = std::env::temp_dir().join(format!("riir-guard-e2e-clone-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&clone);
    let url = format!("file://{}", dir.display());
    git(
        &std::env::temp_dir(),
        &[
            "clone",
            "-q",
            "--depth",
            "1",
            "--branch",
            "change",
            &url,
            clone.to_str().unwrap(),
        ],
    );
    let (code, out) = guard(&clone, &["--base", "main"]);
    assert_eq!(code, 2);
    assert!(out.contains("shallow clone"), "{out}");
    let (code, out) = guard(&clone, &["--base", "HEAD~1"]);
    assert_eq!(code, 2);
    assert!(out.contains("shallow clone"), "{out}");
}

#[test]
fn the_base_may_be_a_file() {
    let dir = repo("file");
    let copy = dir.join("base.toml");
    std::fs::write(&copy, CONTRACT).unwrap();
    assert_eq!(guard(&dir, &["--base-file", "base.toml"]).0, 0);
    edit(&dir, &CONTRACT.replace("1e-9", "1"));
    let (code, out) = guard(&dir, &["--base-file", "base.toml"]);
    assert_eq!(code, 1, "{out}");
}

/// Emptying a failing input hides the failure as well as deleting it does.
#[test]
fn an_input_with_other_content_is_for_a_person_to_review() {
    let dir = repo("content");
    std::fs::write(dir.join("corpus/b"), "").unwrap();
    let (code, out) = guard(&dir, &["--base", "main"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("1 of 3 files in `corpus` have other content: corpus/b (smaller)"),
        "{out}"
    );
    assert!(out.contains("changed, review it"), "{out}");
}

const MASK: &str = "[[diff.replace]]\npattern = 'id-\\d+'\nwith = '<id>'\n";

#[test]
fn a_replace_that_covers_less_is_tighter_and_more_is_looser() {
    let dir = repo("scoped");
    let at = |extra: &str| format!("{CONTRACT}{MASK}{extra}");
    edit(&dir, &at("case = 'corpus/a'\n"));
    git(&dir, &["commit", "-q", "-am", "scoped"]);
    git(&dir, &["checkout", "-q", "-b", "next"]);
    // Narrower: one output of one case.
    edit(&dir, &at("case = 'corpus/a'\noutput = 'stdout'\n"));
    assert_eq!(guard(&dir, &["--base", "change"]).0, 0);
    // Wider: every case.
    edit(&dir, &at(""));
    let (code, out) = guard(&dir, &["--base", "change"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("no longer limited to case `corpus/a`"),
        "{out}"
    );
    // Another case: to review, not to wave through.
    edit(&dir, &at("case = 'corpus/b'\n"));
    let (code, out) = guard(&dir, &["--base", "change"]);
    assert_eq!(code, 1, "{out}");
    assert!(
        out.contains("case `corpus/b` instead of `corpus/a`"),
        "{out}"
    );
}

#[test]
fn a_replace_that_stops_telling_ids_apart_is_looser() {
    let dir = repo("numbered");
    edit(&dir, &format!("{CONTRACT}{MASK}numbered = true\n"));
    git(&dir, &["commit", "-q", "-am", "numbered"]);
    git(&dir, &["checkout", "-q", "-b", "next"]);
    edit(&dir, &format!("{CONTRACT}{MASK}"));
    let (code, out) = guard(&dir, &["--base", "change"]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("no longer numbered"), "{out}");
}

#[test]
fn numbering_a_replace_is_tighter() {
    let dir = repo("numbering");
    edit(&dir, &format!("{CONTRACT}{MASK}"));
    git(&dir, &["commit", "-q", "-am", "plain"]);
    git(&dir, &["checkout", "-q", "-b", "next"]);
    edit(&dir, &format!("{CONTRACT}{MASK}numbered = true\n"));
    assert_eq!(guard(&dir, &["--base", "change"]).0, 0);
}

#[test]
fn inputs_beside_the_contract_folder_are_read_where_they_are() {
    let dir = std::env::temp_dir().join(format!("riir-guard-e2e-outside-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("shared")).unwrap();
    std::fs::create_dir_all(dir.join("proj")).unwrap();
    for n in ["a", "b"] {
        std::fs::write(dir.join("shared").join(n), n).unwrap();
    }
    let contract = CONTRACT.replace("\"corpus\"", "\"../shared\"");
    std::fs::write(dir.join("proj/riir.toml"), contract).unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "."]);
    git(&dir, &["commit", "-q", "-m", "start"]);
    let proj = dir.join("proj");
    let (code, text) = guard(&proj, &["--base", "main"]);
    assert_eq!(code, 0, "{text}");
    std::fs::remove_file(dir.join("shared/b")).unwrap();
    let (code, text) = guard(&proj, &["--base", "main"]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("../shared/b"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
