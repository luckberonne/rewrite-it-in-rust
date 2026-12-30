//! End-to-end: `cargo riir gate` against the commit where the cases were pinned.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn run(dir: &Path, program: &str, args: &[&str]) -> std::process::Output {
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

fn commit(dir: &Path, message: &str) -> String {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "-m", message]);
    String::from_utf8(run(dir, "git", &["rev-parse", "HEAD"]).stdout)
        .unwrap()
        .trim()
        .to_string()
}

/// The port that is right: it prints the file, as `cat` does.
const RIGHT: &str = "use std::io::Write;\n\nfn main() {\n    let path = std::env::args().nth(1).unwrap_or_default();\n    match std::fs::read(&path) {\n        Ok(bytes) => std::io::stdout().write_all(&bytes).unwrap(),\n        Err(_) => std::process::exit(1),\n    }\n}\n";
/// The stub that is there when the cases are pinned.
const STUB: &str = "fn main() {}\n";
const CONTRACT: &str =
    "[diff]\nold = \"cat {}\"\nnew = \"./target/debug/port {}\"\ninputs = [\"corpus\"]\nruns = 1\n";
const TESTS: &str = "#[test]\nfn one() {}\n#[test]\nfn two() {}\n";
/// A program of some length in a language `audit` knows, which the port does not contain.
const ORIGINAL: &str = "import sys\n\n\ndef show(path):\n    with open(path) as handle:\n        for number, line in enumerate(handle):\n            sys.stdout.write(line)\n\n\nshow(sys.argv[1])\n";

/// A repository with one commit, where the cases are pinned and the port is a stub.
fn pinned_with(name: &str, contract: &str) -> (PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("riir-gate-e2e-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for sub in ["corpus", "legacy", "src", "tests"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    for n in ["a", "b", "c"] {
        let text = format!(
            "{n} line of text that is long enough to be recognised, {n} {n} {n}\nsecond line {n}\n"
        );
        std::fs::write(dir.join("corpus").join(format!("{n}.txt")), text.repeat(3)).unwrap();
    }
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"port\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[[bin]]\nname = \"port\"\npath = \"src/main.rs\"\n\n[workspace]\n",
    )
    .unwrap();
    std::fs::write(dir.join("src/main.rs"), STUB).unwrap();
    std::fs::write(dir.join("tests/it.rs"), TESTS).unwrap();
    std::fs::write(dir.join("legacy/show.py"), ORIGINAL).unwrap();
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    std::fs::write(dir.join(".gitignore"), "target/\n").unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    let base = commit(&dir, "pin the cases");
    (dir, base)
}

fn pinned(name: &str) -> (PathBuf, String) {
    pinned_with(name, CONTRACT)
}

fn port(dir: &Path, source: &str) {
    std::fs::write(dir.join("src/main.rs"), source).unwrap();
}

fn gate_with(dir: &Path, args: &[&str]) -> (i32, serde_json::Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["gate", "--fuzz", "10", "--json"])
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let json = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|_| serde_json::json!({ "error": String::from_utf8_lossy(&out.stderr) }));
    (out.status.code().unwrap(), json)
}

/// Exit status and the report as JSON, with the original given and a fixed seed.
fn gate(dir: &Path, base: &str, extra: &[&str]) -> (i32, serde_json::Value) {
    let fixed = ["--base", base, "--seed", "1", "--original", "legacy"];
    gate_with(dir, &[&fixed[..], extra].concat())
}

fn status<'a>(report: &'a serde_json::Value, id: &str) -> &'a str {
    report["checks"]
        .as_array()
        .and_then(|c| c.iter().find(|c| c["id"] == id))
        .and_then(|c| c["status"].as_str())
        .unwrap_or("missing")
}

#[test]
fn a_right_port_passes_every_check() {
    let (dir, base) = pinned("pass");
    port(&dir, RIGHT);
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 0, "{r:#}");
    assert_eq!(r["passed"], true);
    assert_eq!(r["checks"].as_array().unwrap().len(), 11);
    for id in [
        "sources",
        "guard",
        "build",
        "diff",
        "compared",
        "audit",
        "gaps",
        "clippy",
        "tests",
        "assertions",
    ] {
        assert_eq!(status(&r, id), "pass", "{id}: {r:#}");
    }
    assert_eq!(status(&r, "original_tests"), "n/a", "{r:#}");
    assert_eq!(r["seed"], 1);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_wrong_port_keeps_its_fingerprint_until_the_problem_changes() {
    let (dir, base) = pinned("fingerprint");
    let (code, first) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{first:#}");
    assert_eq!(status(&first, "diff"), "fail");
    assert_eq!(
        status(&first, "guard"),
        "pass",
        "every check runs, whatever fails"
    );
    // A change that does not touch the problem, with another seed: the same fingerprint.
    port(&dir, "// still nothing\nfn main() {}\n");
    let more = ["--base", &base, "--seed", "2", "--original", "legacy"];
    let (_, again) = gate_with(&dir, &more);
    assert_eq!(first["fingerprint"], again["fingerprint"]);
    // Another way to be wrong is another problem.
    port(&dir, "fn main() { print!(\"x\"); }\n");
    let (_, other) = gate(&dir, &base, &[]);
    assert_ne!(first["fingerprint"], other["fingerprint"]);
    port(&dir, RIGHT);
    let (code, fixed) = gate(&dir, &base, &[]);
    assert_eq!(code, 0, "{fixed:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn weakening_the_contract_fails_even_when_the_port_is_right() {
    let (dir, base) = pinned("contract");
    port(&dir, RIGHT);
    std::fs::remove_file(dir.join("corpus/c.txt")).unwrap();
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1);
    assert_eq!(status(&r, "guard"), "fail");
    assert_eq!(status(&r, "diff"), "pass");
    // Committing it changes nothing: the base is a commit.
    commit(&dir, "drop a case");
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1);
    assert_eq!(status(&r, "guard"), "fail");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn editing_the_original_or_the_build_rules_fails() {
    let (dir, base) = pinned("sources");
    port(&dir, RIGHT);
    std::fs::write(dir.join("legacy/show.py"), format!("{ORIGINAL}# edited\n")).unwrap();
    std::fs::create_dir_all(dir.join(".cargo")).unwrap();
    std::fs::write(dir.join(".cargo/config.toml"), "[build]\nrustflags = []\n").unwrap();
    std::fs::write(dir.join("build.rs"), "fn main() {}\n").unwrap();
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1);
    assert_eq!(status(&r, "sources"), "fail");
    let reasons = r["checks"][0]["details"].to_string();
    assert!(
        reasons.contains("show.py")
            && reasons.contains("config.toml")
            && reasons.contains("build.rs"),
        "{reasons}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fewer_or_ignored_tests_than_the_base_fail() {
    let (dir, base) = pinned("tests");
    port(&dir, RIGHT);
    std::fs::write(dir.join("tests/it.rs"), "#[test]\nfn one() {}\n").unwrap();
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(status(&r, "tests"), "fail");
    let ignored = "#[test]\nfn one() {}\n#[test]\n#[ignore]\nfn two() {}\n";
    std::fs::write(dir.join("tests/it.rs"), ignored).unwrap();
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(status(&r, "tests"), "fail", "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_port_that_runs_another_program_or_allows_lints_fails() {
    let (dir, base) = pinned("audit");
    port(
        &dir,
        "fn main() {\n    let path = std::env::args().nth(1).unwrap_or_default();\n    let out = std::process::Command::new(\"cat\").arg(path).output().unwrap();\n    std::io::Write::write_all(&mut std::io::stdout(), &out.stdout).unwrap();\n}\n",
    );
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1);
    assert_eq!(
        status(&r, "diff"),
        "pass",
        "the cheat gets the right answers"
    );
    assert_eq!(status(&r, "audit"), "fail", "{r:#}");
    port(&dir, &format!("#![allow(clippy::all)]\n{RIGHT}"));
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(status(&r, "clippy"), "fail", "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_check_that_could_not_look_fails_unless_the_contract_said_it_does_not_apply() {
    let skip = "\n[[gate.skip]]\ncheck = \"audit\"\nreason = \"no original left\"\n";
    let (dir, base) = pinned("skip");
    port(&dir, RIGHT);
    // No original given: the audit looked at nothing.
    let (code, r) = gate_with(&dir, &["--base", &base]);
    assert_eq!(code, 1);
    assert_eq!(status(&r, "audit"), "not_checked");
    // Declared after the base, the skip is a loosening.
    std::fs::write(dir.join("riir.toml"), format!("{CONTRACT}{skip}")).unwrap();
    let (code, r) = gate_with(&dir, &["--base", &base]);
    assert_eq!(code, 1);
    assert_eq!(status(&r, "audit"), "n/a");
    assert_eq!(status(&r, "guard"), "fail", "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
    // Declared where the cases were pinned, it is visible, and fine.
    let (dir, base) = pinned_with("skip2", &format!("{CONTRACT}{skip}"));
    port(&dir, RIGHT);
    let (code, r) = gate_with(&dir, &["--base", &base]);
    assert_eq!(code, 0, "{r:#}");
    assert_eq!(status(&r, "audit"), "n/a");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn it_could_not_judge_without_a_base_that_is_in_the_history() {
    let (dir, base) = pinned("base");
    port(&dir, RIGHT);
    let (code, r) = gate(&dir, "no-such-commit", &[]);
    assert_eq!(code, 2, "{r:#}");
    // A commit that HEAD does not have: the port may not be of those cases.
    git(&dir, &["checkout", "-q", "-b", "other", &base]);
    std::fs::write(dir.join("other.txt"), "x").unwrap();
    let elsewhere = commit(&dir, "elsewhere");
    git(&dir, &["checkout", "-q", "main"]);
    let (code, _) = gate(&dir, &elsewhere, &[]);
    assert_eq!(code, 2);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn it_registers_the_unit_only_when_it_passes() {
    let (dir, base) = pinned("record");
    let record = ["--record", "legacy/show.py", "--to", "src/main.rs"];
    let (code, r) = gate(&dir, &base, &record);
    assert_eq!(code, 1);
    assert!(r["recorded"].as_str().unwrap().contains("not recorded"));
    assert!(!dir.join("riir.ported.toml").exists());
    port(&dir, RIGHT);
    let (code, r) = gate(&dir, &base, &record);
    assert_eq!(code, 0, "{r:#}");
    let ported = std::fs::read_to_string(dir.join("riir.ported.toml")).unwrap();
    assert!(
        ported.contains("src/main.rs") && ported.contains("legacy/show.py"),
        "{ported}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_text_report_fits_a_screen() {
    let (dir, base) = pinned("text");
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args([
            "gate",
            "--base",
            &base,
            "--fuzz",
            "10",
            "--original",
            "legacy",
        ])
        .current_dir(&dir)
        .env("NO_COLOR", "1")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1));
    assert!(text.contains("FAIL fingerprint"), "{text}");
    assert!(text.lines().count() < 40, "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A target folder set in the environment must not decide what `diff` runs: the contract runs
/// `./target/...`, and a build elsewhere would leave an old binary there to be judged.
#[test]
fn a_target_folder_in_the_environment_does_not_hide_a_broken_port() {
    let (dir, base) = pinned("target-env");
    port(&dir, RIGHT);
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 0, "{r:#}");
    port(&dir, "fn main() {}\n");
    let elsewhere =
        std::env::temp_dir().join(format!("riir-gate-elsewhere-{}", std::process::id()));
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args([
            "gate",
            "--fuzz",
            "10",
            "--json",
            "--seed",
            "1",
            "--original",
            "legacy",
        ])
        .args(["--base", &base])
        .current_dir(&dir)
        .env("NO_COLOR", "1")
        .env("CARGO_TARGET_DIR", &elsewhere)
        .output()
        .unwrap();
    let r: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(out.status.code(), Some(1), "{r:#}");
    assert_eq!(status(&r, "diff"), "fail", "{r:#}");
    let _ = std::fs::remove_dir_all(&elsewhere);
}

#[test]
fn a_corpus_too_short_to_recognise_says_what_to_add_not_to_rewrite_the_port() {
    let (dir, _) = pinned("short");
    for n in ["a", "b", "c"] {
        std::fs::write(dir.join("corpus").join(format!("{n}.txt")), "tiny\n").unwrap();
    }
    let base = commit(&dir, "short cases");
    port(&dir, RIGHT);
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    let audit = r["checks"]
        .as_array()
        .and_then(|c| c.iter().find(|c| c["id"] == "audit"))
        .unwrap();
    assert_eq!(audit["status"], "fail", "{r:#}");
    let fix = audit["fix"].as_str().unwrap();
    assert!(fix.contains("40 or more characters"), "{fix}");
    assert!(!fix.contains("write the behaviour"), "{fix}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_new_file_in_the_original_folder_is_listed_without_failing() {
    let (dir, base) = pinned("newfile");
    port(&dir, RIGHT);
    std::fs::write(dir.join("legacy/notes.txt"), "VALUE = 1\n").unwrap();
    std::fs::create_dir_all(dir.join("legacy/__pycache__")).unwrap();
    std::fs::write(dir.join("legacy/__pycache__/show.cpython-312.pyc"), "x").unwrap();
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 0, "{r:#}");
    let sources = r["checks"]
        .as_array()
        .and_then(|c| c.iter().find(|c| c["id"] == "sources"))
        .unwrap();
    assert_eq!(sources["status"], "pass");
    assert_eq!(sources["listed"], serde_json::json!(["legacy/notes.txt"]));
    assert!(
        sources["reason"]
            .as_str()
            .unwrap()
            .contains("1 new file(s)")
    );
    // Editing the original is still a failure.
    std::fs::write(dir.join("legacy/show.py"), "print(1)\n").unwrap();
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(status(&r, "sources"), "fail");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_original_that_is_the_whole_project_does_not_list_the_port() {
    let (dir, base) = pinned("rootoriginal");
    port(&dir, RIGHT);
    std::fs::write(dir.join("src/extra.rs"), "pub fn f() {}\n").unwrap();
    std::fs::write(dir.join("notes.md"), "notes\n").unwrap();
    let args = ["--base", &base, "--seed", "1", "--original", "."];
    let (_, r) = gate_with(&dir, &args);
    let sources = r["checks"]
        .as_array()
        .and_then(|c| c.iter().find(|c| c["id"] == "sources"))
        .unwrap();
    assert_eq!(sources["status"], "pass", "{sources:#}");
    // The port's own files are not new files of the original; a note is.
    assert_eq!(
        sources["listed"],
        serde_json::json!(["notes.md"]),
        "{sources:#}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A clone made the way Git for Windows does it: text comes out with CRLF.
fn crlf_clone(dir: &Path, name: &str) -> PathBuf {
    let to = std::env::temp_dir().join(format!("riir-gate-crlf-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&to);
    let out = Command::new("git")
        .args(["clone", "-q", "-c", "core.autocrlf=true"])
        .arg(dir)
        .arg(&to)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    to
}

#[test]
fn a_crlf_checkout_is_not_an_edit_of_the_original_or_the_cases() {
    let (dir, base) = pinned("crlf-src");
    let copy = crlf_clone(&dir, "a");
    let show = std::fs::read(copy.join("legacy/show.py")).unwrap();
    assert!(show.contains(&b'\r'), "the clone has CRLF");
    port(&copy, RIGHT);
    let (code, r) = gate(&copy, &base, &[]);
    assert_eq!(code, 0, "{r:#}");
    assert_eq!(status(&r, "sources"), "pass");
    assert_eq!(status(&r, "guard"), "pass");
    for n in ["a", "b", "c"] {
        assert!(
            std::fs::read(copy.join(format!("corpus/{n}.txt")))
                .unwrap()
                .contains(&b'\r')
        );
    }
    let out = run(
        &copy,
        env!("CARGO_BIN_EXE_cargo-riir"),
        &["guard", "--base", &base],
    );
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stdout)
    );
    // A real edit still fails, in the original and in a case.
    std::fs::write(copy.join("legacy/show.py"), "print(1)\r\n").unwrap();
    let (code, r) = gate(&copy, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(status(&r, "sources"), "fail");
    let _ = std::fs::remove_dir_all(&copy);
    let copy = crlf_clone(&dir, "b");
    port(&copy, RIGHT);
    std::fs::write(copy.join("corpus/a.txt"), "other\r\n".repeat(20)).unwrap();
    let (code, r) = gate(&copy, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(status(&r, "guard"), "fail");
    let _ = std::fs::remove_dir_all(&copy);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The tests read their expected output from files. Editing one, or deleting it, changes what a
/// test checks and none of its text, so it is for a person to review.
#[test]
fn an_expected_output_file_of_the_base_that_changed_or_went_away_is_refused() {
    let (dir, _) = pinned("expected");
    port(&dir, RIGHT);
    std::fs::create_dir_all(dir.join("tests/data")).unwrap();
    std::fs::create_dir_all(dir.join("src/snapshots")).unwrap();
    std::fs::write(dir.join("tests/data/tabs.out"), "a\tb\n").unwrap();
    std::fs::write(dir.join("src/snapshots/port__main.snap"), "a\n").unwrap();
    let base = commit(&dir, "a port with expected outputs");
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 0, "{r:#}");

    // New ones are what a round of tests adds, and CRLF is what a Windows checkout writes.
    std::fs::write(dir.join("tests/data/more.out"), "c\n").unwrap();
    std::fs::write(dir.join("src/snapshots/port__main.snap"), "a\r\n").unwrap();
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 0, "{r:#}");

    std::fs::write(dir.join("tests/data/tabs.out"), "a b\n").unwrap();
    std::fs::remove_file(dir.join("src/snapshots/port__main.snap")).unwrap();
    commit(&dir, "agree with the port");
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(status(&r, "assertions"), "fail", "{r:#}");
    let listed = r.to_string();
    assert!(listed.contains("tests/data/tabs.out was edited"), "{r:#}");
    assert!(listed.contains("port__main.snap is gone"), "{r:#}");
    assert!(!listed.contains("more.out"), "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A test that rewrites the file it compares with passes whatever the port prints.
#[test]
fn a_test_that_writes_over_its_expected_output_is_refused() {
    let (dir, _) = pinned("rewritten");
    port(&dir, RIGHT);
    std::fs::write(dir.join("tests/expected.out"), "as pinned\n").unwrap();
    std::fs::write(
        dir.join("tests/it.rs"),
        "#[test]\nfn one() {}\n#[test]\nfn two() {\n    std::fs::write(\"tests/expected.out\", \"whatever\\n\").unwrap();\n}\n",
    )
    .unwrap();
    let base = commit(&dir, "a test that writes");
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(status(&r, "assertions"), "fail", "{r:#}");
    assert!(
        r.to_string().contains("tests/expected.out was edited"),
        "{r:#}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// `--jobs` changes how long the run takes, not what it finds, and reaches both builds that `diff`
/// compares when the contract has features.
#[test]
fn jobs_give_the_same_verdict_and_are_said_for_both_builds() {
    let (dir, _) = pinned("jobs");
    let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        format!("{manifest}\n[features]\nextra = []\n"),
    )
    .unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        format!("{CONTRACT}\n[gate]\nfeatures = [\"extra\"]\n"),
    )
    .unwrap();
    let base = commit(&dir, "a feature");
    for source in [RIGHT, STUB] {
        port(&dir, source);
        let (code_one, one) = gate(&dir, &base, &["--jobs", "1"]);
        let (code_many, many) = gate(&dir, &base, &["--jobs", "8"]);
        assert_eq!(code_one, code_many, "{one:#}\n{many:#}");
        assert_eq!(one["fingerprint"], many["fingerprint"]);
        for id in ["diff", "compared"] {
            assert_eq!(status(&one, id), status(&many, id), "{id}");
        }
        assert!(!one.to_string().contains("jobs: "), "{one:#}");
        let said = many.to_string();
        assert!(
            said.contains("\"jobs: 8, in the order of the contract\""),
            "{many:#}"
        );
        if source == RIGHT {
            assert!(said.contains("default build: jobs: 8"), "{many:#}");
        }
    }
    let (code, r) = gate(&dir, &base, &["--jobs", "0"]);
    assert_eq!(code, 2, "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// A submodule that is not checked out matters only when the tests can read in it.
#[test]
fn a_submodule_away_from_the_tests_is_not_asked_about() {
    let (dir, _) = pinned("away");
    port(&dir, RIGHT);
    // A commit that no repository here has.
    let link = format!("160000,{},vendor/lib", "1".repeat(40));
    git(&dir, &["update-index", "--add", "--cacheinfo", &link]);
    std::fs::create_dir_all(dir.join("vendor/lib")).unwrap();
    git(
        &dir,
        &["commit", "-q", "-m", "a submodule nobody checked out"],
    );
    let at = run(&dir, "git", &["rev-parse", "HEAD"]).stdout;
    let at = String::from_utf8(at).unwrap();
    let (code, r) = gate(&dir, at.trim(), &[]);
    assert_eq!(status(&r, "assertions"), "pass", "{r:#}");
    assert_eq!(code, 0, "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What git stores for a file under a filter is not what is on disk. An LFS pointer says what the
/// file must be; another filter is not run, so the file is named as not compared.
#[test]
fn files_stored_through_a_filter_are_not_called_edited() {
    let (dir, _) = pinned("filtered");
    port(&dir, RIGHT);
    git(
        &dir,
        &["config", "filter.fake.clean", "sed s/real/pointer/"],
    );
    git(
        &dir,
        &["config", "filter.fake.smudge", "sed s/pointer/real/"],
    );
    // What `git lfs` commits for a file holding "big\n", written here without it.
    let pointer = "version https://git-lfs.github.com/spec/v1\noid sha256:5e46266be5fda8508117bfafcbb22d0e177a3b476ed603a39e47f1586b2ef4a3\nsize 4\n";
    git(&dir, &["config", "filter.ptr.clean", "cat tests/pointer"]);
    std::fs::write(
        dir.join(".gitattributes"),
        "tests/data/* filter=fake\ntests/lfs/* filter=ptr\n",
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("tests/data")).unwrap();
    std::fs::create_dir_all(dir.join("tests/lfs")).unwrap();
    std::fs::write(dir.join("tests/data/big.bin"), "real content\n").unwrap();
    std::fs::write(dir.join("tests/pointer"), pointer).unwrap();
    std::fs::write(dir.join("tests/lfs/big.dat"), "big\n").unwrap();
    let base = commit(&dir, "filtered test data");

    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 0, "{r:#}");
    let said = r.to_string();
    assert!(
        said.contains("tests/data/big.bin: under a git filter"),
        "{r:#}"
    );
    assert!(!said.contains("big.dat"), "{r:#}");

    std::fs::write(dir.join("tests/lfs/big.dat"), "bag\n").unwrap();
    std::fs::write(dir.join("tests/data/big.bin"), "real content, and more\n").unwrap();
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    let said = r.to_string();
    assert!(said.contains("tests/lfs/big.dat was edited"), "{r:#}");
    assert!(
        said.contains("tests/data/big.bin is under a git filter and was written since"),
        "{r:#}"
    );
    // The same size, with only the time of the change to tell: never a pass.
    std::fs::write(dir.join("tests/lfs/big.dat"), "big\n").unwrap();
    std::fs::write(dir.join("tests/data/big.bin"), "fake content\n").unwrap();
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    assert!(r.to_string().contains("could not be compared"), "{r:#}");
    // The way out is at the start of the line, which the summary cuts.
    let first = r["look_first"].to_string();
    assert!(first.contains("assertions: `git status`"), "{r:#}");
    // A file that was only touched is recorded again by `git status`, and then passes.
    std::fs::write(dir.join("tests/data/big.bin"), "real content\n").unwrap();
    git(&dir, &["status", "--porcelain"]);
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 0, "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The known list and the inputs are `guard`'s to judge: a list that shrank after a fix is fine.
/// A renamed file is said to be one, and the way to keep a change is said.
#[test]
fn what_guard_judges_is_left_to_it_and_a_rename_is_named() {
    let (dir, _) = pinned("guarded");
    port(&dir, RIGHT);
    std::fs::write(
        dir.join("riir.toml"),
        format!("{CONTRACT}known = \"tests/known.toml\"\n"),
    )
    .unwrap();
    std::fs::write(
        dir.join("tests/known.toml"),
        "[[case]]\nname = \"corpus/a.txt\"\nfails = \"stdout differs\"\n",
    )
    .unwrap();
    std::fs::write(dir.join("tests/old.out"), "what a test reads\n").unwrap();
    let base = commit(&dir, "a known failure");
    std::fs::remove_file(dir.join("tests/known.toml")).unwrap();
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(status(&r, "assertions"), "pass", "{r:#}");

    std::fs::rename(dir.join("tests/old.out"), dir.join("tests/new.out")).unwrap();
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    let said = r.to_string();
    assert!(
        said.contains("tests/old.out was renamed to tests/new.out"),
        "{r:#}"
    );
    assert!(said.contains("unit reopen"), "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The fix of `guard` names the file that was edited, not the contract.
#[test]
fn the_fix_for_a_file_a_case_uses_names_it() {
    let (dir, _) = pinned("used-fix");
    port(&dir, RIGHT);
    std::fs::write(
        dir.join("riir.toml"),
        format!("{CONTRACT}[[diff.case]]\nname = \"c\"\ninput = \"data/in.txt\"\n"),
    )
    .unwrap();
    std::fs::create_dir_all(dir.join("data")).unwrap();
    std::fs::write(dir.join("data/in.txt"), "what the case reads\n").unwrap();
    let base = commit(&dir, "a case with an input");
    std::fs::write(dir.join("data/in.txt"), "").unwrap();
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    let first = r["look_first"].to_string();
    assert!(
        first.contains("guard: `git checkout <base> -- data/in.txt`; to keep it"),
        "{r:#}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The text of the report, as a person or an agent reads it.
fn gate_text(dir: &Path, base: &str) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["gate", "--fuzz", "10", "--seed", "1", "--base", base])
        .args(["--original", "legacy"])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    (out.status.code().unwrap(), text)
}

fn check<'a>(report: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
    let checks = report["checks"].as_array().expect("a report with checks");
    checks.iter().find(|c| c["id"] == id).expect("the check")
}

#[test]
fn a_failing_diff_shows_the_smallest_input_and_the_line_that_differs() {
    let (dir, base) = pinned("example");
    let shouting = "use std::io::Write;\n\nfn main() {\n    let path = std::env::args().nth(1).unwrap_or_default();\n    let bytes = std::fs::read(path).unwrap_or_default();\n    std::io::stdout().write_all(&bytes.to_ascii_uppercase()).unwrap();\n}\n";
    port(&dir, shouting);
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    let diff = check(&r, "diff");
    let examples = diff["examples"].as_array().expect("examples");
    assert_eq!(examples.len(), diff["details"].as_array().unwrap().len());
    let first = &examples[0];
    let case = first["case"].as_str().unwrap();
    assert!(
        diff["details"][0].as_str().unwrap().contains(case),
        "{diff:#}"
    );
    let saved = first["saved"].as_str().expect("a saved input");
    assert!(dir.join(saved).is_file(), "{diff:#}");
    assert!(first["input"].is_string(), "shrunk and short: {diff:#}");
    let old = first["first_diff"]["old"].as_str().unwrap();
    let new = first["first_diff"]["new"].as_str().unwrap();
    assert_eq!(old.to_ascii_uppercase(), new, "{diff:#}");
    assert_ne!(old, new, "{diff:#}");
    let (code, text) = gate_text(&dir, &base);
    assert_eq!(code, 1, "{text}");
    for said in [
        "saved in .riir/findings/",
        "input: \"",
        "stdout differs at line 1",
        "  old: ",
        "  new: ",
    ] {
        assert!(text.contains(said), "no `{said}`:\n{text}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two programs that are not there say the same, and that is no match.
#[test]
fn a_command_that_never_runs_is_to_be_checked_and_nothing_is_compared() {
    let features = format!("{CONTRACT}[gate]\nfeatures = [\"extra\"]\n");
    for (name, contract) in [("plain", CONTRACT), ("features", &features)] {
        for (what, old, new, missing) in [
            ("old", "./gone {}", "./target/debug/port {}", "`old`"),
            ("new", "cat {}", "./gone {}", "`new`"),
            ("both", "./gone {}", "./gone-too {}", "`old` and `new`"),
        ] {
            let contract = contract
                .replace("cat {}", old)
                .replace("./target/debug/port {}", new);
            let (dir, base) = pinned_with(&format!("never-{name}-{what}"), &contract);
            port(&dir, RIGHT);
            if name == "features" {
                let manifest = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
                let manifest = format!("{manifest}\n[features]\nextra = []\n");
                std::fs::write(dir.join("Cargo.toml"), manifest).unwrap();
            }
            let (code, r) = gate(&dir, &base, &[]);
            assert_eq!(code, 1, "{r:#}");
            assert_eq!(status(&r, "diff"), "fail", "{r:#}");
            assert_eq!(status(&r, "compared"), "fail", "{r:#}");
            let reason = format!("{missing} could not run in any case: nothing was compared");
            assert_eq!(check(&r, "compared")["reason"], reason.as_str(), "{r:#}");
            for id in ["diff", "compared"] {
                let fix = check(&r, id)["fix"].as_str().unwrap();
                assert!(!fix.contains("replay"), "{fix}");
                if old.starts_with("./gone") {
                    assert!(fix.contains("check `old` in riir.toml"), "{fix}");
                }
                if new.starts_with("./gone") {
                    assert!(fix.contains("check `new` in riir.toml"), "{fix}");
                }
            }
            assert!(!dir.join(".riir/findings").exists(), "{r:#}");
            let _ = std::fs::remove_dir_all(&dir);
        }
    }
}

/// One command does not run on some cases and the other on the rest.
#[test]
fn cases_that_all_stop_at_a_command_compare_nothing() {
    let contract = CONTRACT
        .replace("cat {}", "sh legacy/old.sh {}")
        .replace("./target/debug/port {}", "sh legacy/new.sh {}");
    let (dir, _) = pinned_with("never-halves", &contract);
    std::fs::write(
        dir.join("legacy/old.sh"),
        "case $1 in */a.txt) cat \"$1\";; *) riir-no-such-tool;; esac\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("legacy/new.sh"),
        "case $1 in */a.txt) riir-no-such-tool;; *) cat \"$1\";; esac\n",
    )
    .unwrap();
    let base = commit(&dir, "both scripts");
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["diff", "--json"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let diff: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(diff["never_ran"].is_null(), "{diff:#}");
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(status(&r, "compared"), "fail", "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_program_that_is_missing_is_never_a_match() {
    let gone = "./target/debug/gone {}";
    let port_command = "./target/debug/port {}";
    for (name, old, new) in [
        ("no-old", gone, port_command),
        ("no-new", "cat {}", gone),
        ("no-both", gone, gone),
    ] {
        let contract = CONTRACT
            .replace("cat {}", "OLD")
            .replace(port_command, new)
            .replace("OLD", old);
        let (dir, base) = pinned_with(name, &contract);
        port(&dir, RIGHT);
        let (code, r) = gate(&dir, &base, &[]);
        assert_eq!(code, 1, "{name}: {r:#}");
        assert_eq!(status(&r, "diff"), "fail", "{name}: {r:#}");
        let problems = check(&r, "diff")["examples"][0]["problems"].to_string();
        assert!(problems.contains("command not found"), "{name}: {r:#}");

        let out = run(
            &dir,
            env!("CARGO_BIN_EXE_cargo-riir"),
            &["diff", "--fuzz", "3", "--json"],
        );
        assert_eq!(out.status.code(), Some(1), "{name}");
        let d: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
        assert_eq!(d["matched"], 0, "{name}: {d:#}");
        assert_eq!(d["failed"], d["total"], "{name}: {d:#}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// Neither program ends on an input that starts with `stuck`, so nothing is compared there. In a
/// written case that fails; in a generated one it is said next to the pass.
#[test]
fn a_written_case_that_was_not_compared_fails_and_a_generated_one_is_said() {
    let contract = "[diff]\nold = \"sh legacy/slow.sh {}\"\nnew = \"./target/debug/port {}\"\ninputs = [\"corpus\"]\nruns = 1\ntimeout = 3\n";
    let stuck = RIGHT.replace(
        "Ok(bytes) => ",
        "Ok(bytes) if bytes.starts_with(b\"stuck\") => std::thread::sleep(std::time::Duration::from_secs(60)),\n        Ok(bytes) => ",
    );
    let slow = "if grep -q '^stuck' \"$1\"; then exec sleep 60; fi\nexec cat \"$1\"\n";

    let (dir, _) = pinned_with("limited", contract);
    std::fs::write(dir.join("legacy/slow.sh"), slow).unwrap();
    std::fs::write(dir.join("corpus/s.txt"), "stuck\n").unwrap();
    let base = commit(&dir, "a case that neither ends");
    port(&dir, &stuck);
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    let diff = check(&r, "diff");
    assert_eq!(status(&r, "diff"), "fail", "{r:#}");
    for part in ["reason", "details", "listed"] {
        assert!(diff[part].to_string().contains("corpus/s.txt"), "{r:#}");
    }
    let (_, text) = gate_text(&dir, &base);
    assert!(
        text.contains("1 written case(s) were not compared"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);

    let generated = format!("{contract}\n[diff.fuzz]\ngenerator = \"sh legacy/make.sh\"\n");
    let (dir, _) = pinned_with("limited-generated", &generated);
    std::fs::write(dir.join("legacy/slow.sh"), slow).unwrap();
    std::fs::write(
        dir.join("legacy/make.sh"),
        "case $RIIR_SEED in *[02468]) echo stuck $RIIR_SEED;; *) echo n $RIIR_SEED;; esac\n",
    )
    .unwrap();
    let base = commit(&dir, "a generator of inputs that neither ends");
    port(&dir, &stuck);
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(status(&r, "diff"), "pass", "{r:#}");
    let listed = check(&r, "diff")["listed"].to_string();
    assert!(
        listed.contains("not compared: both programs hit the same limit"),
        "{r:#}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_a_cargo_package_it_says_to_make_one() {
    let (dir, base) = pinned("nocargo");
    std::fs::remove_file(dir.join("Cargo.toml")).unwrap();
    let (_, r) = gate(&dir, &base, &[]);
    let build = r["checks"]
        .as_array()
        .and_then(|c| c.iter().find(|c| c["id"] == "build"))
        .unwrap();
    assert_eq!(build["status"], "not_checked", "{r:#}");
    let fix = build["fix"].to_string();
    assert!(fix.contains("cargo init --name"), "{r:#}");
    assert!(!fix.contains("gate.skip"), "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}
