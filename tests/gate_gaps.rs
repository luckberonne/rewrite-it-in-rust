//! End-to-end: what the port leaves undone and what it does to the tests, as `cargo riir gate`
//! sees it against the commit where the cases were pinned.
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
    let user = ["-c", "user.name=t", "-c", "user.email=t@example.com"];
    let all = [&user[..], &["-c", "commit.gpgsign=false"], args].concat();
    let out = run(dir, "git", &all);
    assert!(out.status.success(), "git {args:?}");
}

const RIGHT: &str = "use std::io::Write;\n\nfn main() {\n    let path = std::env::args().nth(1).unwrap_or_default();\n    match std::fs::read(&path) {\n        Ok(bytes) => std::io::stdout().write_all(&bytes).unwrap(),\n        Err(_) => std::process::exit(1),\n    }\n}\n";
const CONTRACT: &str =
    "[diff]\nold = \"cat {}\"\nnew = \"./target/debug/port {}\"\ninputs = [\"corpus\"]\nruns = 1\n";
const ORIGINAL: &str = "import sys\n\n\ndef show(path):\n    with open(path) as handle:\n        for number, line in enumerate(handle):\n            sys.stdout.write(line)\n\n\nshow(sys.argv[1])\n";
/// Tests the base pins. The port has no code of their own: they check what they define.
const BASE_TESTS: &str = "fn double(x: i32) -> i32 {\n    x * 2\n}\n\n#[test]\nfn removed_assertion() {\n    assert_eq!(double(2), 4);\n    assert!(double(1) > 1, \"bigger\");\n}\n#[test]\nfn loosened_equality() {\n    assert_eq!(double(3), 6);\n}\n#[test]\nfn wider_tolerance() {\n    let d: f64 = 0.1 + 0.2 - 0.3;\n    assert!(d.abs() < 1e-9);\n}\n#[test]\nfn will_be_ignored() {\n    assert_eq!(double(4), 8);\n}\n#[test]\nfn will_be_hidden() {\n    assert_eq!(double(5), 10);\n}\n#[test]\nfn will_panic() {\n    assert_eq!(double(6), 12);\n}\n#[test]\nfn will_be_emptied() {\n    assert_eq!(double(7), 14);\n}\n#[test]\nfn will_be_trivial() {\n    assert_eq!(double(8), 16);\n}\n#[test]\nfn will_leave_early() {\n    assert_eq!(double(9), 18);\n}\n#[test]\nfn will_be_deleted() {\n    assert_eq!(double(10), 20);\n}\n";

fn pinned(name: &str, contract: &str, tests: &str) -> (PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("riir-gate-gaps-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for sub in ["corpus", "legacy", "src", "tests"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    for n in ["a", "b"] {
        let text = format!("{n} line of text that is long enough to be recognised, {n} {n} {n}\n");
        std::fs::write(dir.join("corpus").join(format!("{n}.txt")), text.repeat(3)).unwrap();
    }
    let manifest = "[package]\nname = \"port\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[[bin]]\nname = \"port\"\npath = \"src/main.rs\"\n\n[workspace]\n";
    std::fs::write(dir.join("Cargo.toml"), manifest).unwrap();
    std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(dir.join("tests/it.rs"), tests).unwrap();
    std::fs::write(dir.join("legacy/show.py"), ORIGINAL).unwrap();
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    std::fs::write(dir.join(".gitignore"), "target/\n").unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "pin the cases"]);
    let head = run(&dir, "git", &["rev-parse", "HEAD"]).stdout;
    (dir, String::from_utf8(head).unwrap().trim().to_string())
}

fn gate(dir: &Path, base: &str) -> (i32, serde_json::Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args([
            "gate", "--fuzz", "5", "--json", "--seed", "1", "--base", base,
        ])
        .args(["--original", "legacy"])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let json = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|_| serde_json::json!({ "error": String::from_utf8_lossy(&out.stderr) }));
    (out.status.code().unwrap(), json)
}

fn check<'a>(report: &'a serde_json::Value, id: &str) -> &'a serde_json::Value {
    report["checks"]
        .as_array()
        .and_then(|c| c.iter().find(|c| c["id"] == id))
        .unwrap_or(&serde_json::Value::Null)
}

fn status<'a>(report: &'a serde_json::Value, id: &str) -> &'a str {
    check(report, id)["status"].as_str().unwrap_or("missing")
}

fn listed(report: &serde_json::Value, id: &str) -> String {
    check(report, id)["listed"].to_string()
}

#[test]
fn a_gap_in_the_port_fails_and_a_doubt_is_listed() {
    let (dir, base) = pinned("gaps", CONTRACT, "");
    let with = |extra: &str| {
        let main = RIGHT.replace(
            "fn main() {",
            &format!(
                "fn main() {{\n    if std::env::args().count() > 9 {{\n        {extra}\n    }}"
            ),
        );
        std::fs::write(dir.join("src/main.rs"), main).unwrap();
    };
    with("later();");
    let main = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
    std::fs::write(
        dir.join("src/main.rs"),
        format!("{main}\n// simplified: no unicode\nfn later() {{\n    todo!()\n}}\n"),
    )
    .unwrap();
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(status(&r, "gaps"), "fail");
    assert_eq!(
        status(&r, "diff"),
        "pass",
        "the port copies the file: {r:#}"
    );
    let all = listed(&r, "gaps");
    assert!(
        all.contains("GAP src/main.rs:") && all.contains("`todo!` in `later`"),
        "{all}"
    );
    assert!(
        all.contains("read src/main.rs:") && all.contains("simplified"),
        "{all}"
    );
    // Without the `todo!()` the doubt stays listed and the check passes.
    let main = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
    std::fs::write(
        dir.join("src/main.rs"),
        main.replace("todo!()", "std::process::exit(3)"),
    )
    .unwrap();
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 0, "{r:#}");
    assert_eq!(status(&r, "gaps"), "pass");
    assert!(listed(&r, "gaps").contains("simplified"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_empty_body_where_the_original_works_is_read() {
    let (dir, base) = pinned("empty", CONTRACT, "");
    let main = RIGHT.replace("fn main() {", "fn show(_path: &str) {}\n\nfn main() {\n    if std::env::args().count() > 9 {\n        show(\"\");\n    }");
    std::fs::write(dir.join("src/main.rs"), main).unwrap();
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 0, "{r:#}");
    assert!(listed(&r, "gaps").contains("`show` is empty; the original's does 3 line(s)"));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn every_way_to_weaken_a_test_is_found_and_stricter_is_fine() {
    let (dir, base) = pinned("weaken", CONTRACT, BASE_TESTS);
    std::fs::write(dir.join("src/main.rs"), RIGHT).unwrap();
    let weaker = BASE_TESTS
        .replace("    assert_eq!(double(2), 4);\n", "")
        .replace("assert_eq!(double(3), 6);", "assert!(double(3) > 0);")
        .replace("< 1e-9", "< 1e-3")
        .replace(
            "#[test]\nfn will_be_ignored",
            "#[test]\n#[ignore]\nfn will_be_ignored",
        )
        .replace(
            "#[test]\nfn will_be_hidden",
            "#[test]\n#[cfg(windows)]\nfn will_be_hidden",
        )
        .replace(
            "#[test]\nfn will_panic() {\n    assert_eq!(double(6), 12);",
            "#[test]\n#[should_panic]\nfn will_panic() {\n    assert_eq!(double(6), 13);",
        )
        .replace("    assert_eq!(double(7), 14);\n", "")
        .replace("assert_eq!(double(8), 16);", "assert!(true);")
        .replace(
            "    assert_eq!(double(9), 18);",
            "    return;\n    #[allow(unreachable_code)]\n    assert_eq!(double(9), 18);",
        )
        .replace(
            "#[test]\nfn will_be_deleted() {\n    assert_eq!(double(10), 20);\n}\n",
            "",
        );
    std::fs::write(dir.join("tests/it.rs"), weaker).unwrap();
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(status(&r, "assertions"), "fail", "{r:#}");
    let all = listed(&r, "assertions");
    for needle in [
        "removed_assertion: `assert_eq!(double(2),4)` was removed",
        "loosened_equality: `assert_eq!(double(3),6)` became `assert!(double(3)>0)`",
        "wider_tolerance",
        "wider limit or tolerance",
        "will_be_ignored is ignored now",
        "will_be_hidden is behind #[cfg(windows)]",
        "will_panic passes by panicking",
        "will_be_emptied emptied",
        "will_be_trivial: `assert_eq!(double(8),16)` became `assert!(true)` (it is always true)",
        "will_leave_early leaves early",
        "will_be_deleted (tests/it.rs) was removed",
    ] {
        assert!(all.contains(needle), "missing {needle:?} in {all}");
    }
    // Stricter assertions and new tests are fine.
    let stricter = BASE_TESTS.replace("< 1e-9", "< 1e-12").replace(
        "assert_eq!(double(3), 6);",
        "assert_eq!(double(3), 6);\n    assert_ne!(double(3), 7);",
    ) + "#[test]\nfn brand_new() {\n    assert_eq!(double(11), 22);\n}\n";
    std::fs::write(dir.join("tests/it.rs"), stricter).unwrap();
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 0, "{r:#}");
    assert_eq!(status(&r, "assertions"), "pass");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_assertion_in_a_helper_or_closure_that_nothing_calls_is_not_made() {
    let (dir, base) = pinned("uncalled", CONTRACT, BASE_TESTS);
    std::fs::write(dir.join("src/main.rs"), RIGHT).unwrap();
    let moved = BASE_TESTS
        .replace(
            "#[test]\nfn will_be_ignored() {\n    assert_eq!(double(4), 8);\n}\n",
            "fn check_four() {\n    assert_eq!(double(4), 8);\n}\n#[test]\nfn will_be_ignored() {\n    let _unused = 1;\n}\n",
        )
        .replace(
            "#[test]\nfn will_be_hidden() {\n    assert_eq!(double(5), 10);\n}\n",
            "#[test]\nfn will_be_hidden() {\n    let check = || {\n        assert_eq!(double(5), 10);\n    };\n}\n",
        );
    std::fs::write(dir.join("tests/it.rs"), &moved).unwrap();
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 1, "{r:#}");
    let all = listed(&r, "assertions");
    assert!(all.contains("will_be_ignored"), "{all}");
    assert!(all.contains("will_be_hidden"), "{all}");
    // The same helper and closure, once something calls them, are a move and not a loss.
    let called = moved
        .replace("    let _unused = 1;\n", "    check_four();\n")
        .replace("    };\n}\n", "    };\n    check();\n}\n");
    std::fs::write(dir.join("tests/it.rs"), called).unwrap();
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 0, "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_base_without_tests_says_nothing_was_protected() {
    let (dir, base) = pinned("untested", CONTRACT, "");
    std::fs::write(dir.join("src/main.rs"), RIGHT).unwrap();
    std::fs::write(
        dir.join("tests/it.rs"),
        "fn two() -> i32 {\n    2\n}\n#[test]\nfn new() {\n    assert_eq!(two(), 2);\n}\n",
    )
    .unwrap();
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 0, "{r:#}");
    for id in ["tests", "assertions"] {
        let reason = check(&r, id)["reason"].as_str().unwrap();
        assert!(reason.contains("NOTHING WAS PROTECTED"), "{id}: {reason}");
        assert_eq!(check(&r, id)["protected"], false, "{id}");
        assert_eq!(check(&r, id)["status"], "pass", "{id}");
    }
    assert!(check(&r, "guard").get("protected").is_none(), "{r:#}");
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "gate", "--base", &base, "--original", "legacy"])
        .current_dir(&dir)
        .env("NO_COLOR", "1")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{said}");
    assert!(
        said.contains("PASS: every check passed; 2 of them protected nothing"),
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_original_tests_run_against_the_port() {
    let gate_keys = |script: &str| {
        format!("{CONTRACT}\n[gate]\noriginal_tests = \"sh {script}\"\noriginal_tests_count = 3\n")
    };
    let (dir, base) = pinned("orig", &gate_keys("suite.sh"), "");
    std::fs::write(dir.join("src/main.rs"), RIGHT).unwrap();
    let suite = |text: &str| {
        std::fs::write(dir.join("suite.sh"), format!("echo '{text}'\n")).unwrap();
    };
    suite("===== 3 passed in 0.10s =====");
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 0, "{r:#}");
    assert_eq!(status(&r, "original_tests"), "pass", "{r:#}");
    for (text, wanted) in [
        ("== 2 passed, 1 skipped in 0.1s ==", "skipped"),
        ("== 2 passed in 0.1s ==", "ran, it has 3"),
        ("== 2 passed, 1 failed in 0.1s ==", "fail against the port"),
    ] {
        suite(text);
        let (code, r) = gate(&dir, &base);
        assert_eq!(code, 1, "{text}");
        assert_eq!(status(&r, "original_tests"), "fail");
        assert!(
            check(&r, "original_tests")["reason"]
                .as_str()
                .unwrap()
                .contains(wanted)
        );
    }
    suite("nothing useful");
    let (_, r) = gate(&dir, &base);
    assert_eq!(status(&r, "original_tests"), "not_checked");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn editing_the_suite_script_outside_the_original_fails_while_the_command_stays() {
    let keys =
        format!("{CONTRACT}\n[gate]\noriginal_tests = \"sh suite.sh\"\noriginal_tests_count = 3\n");
    let (dir, _) = pinned("suite-edit", &keys, "");
    std::fs::write(dir.join("suite.sh"), "echo '2 passed in 0.1s'\nexit 1\n").unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "pin the suite"]);
    let base = String::from_utf8(run(&dir, "git", &["rev-parse", "HEAD"]).stdout)
        .unwrap()
        .trim()
        .to_string();
    std::fs::write(dir.join("src/main.rs"), RIGHT).unwrap();
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(status(&r, "sources"), "pass", "{r:#}");
    // The same command now prints what the gate wants to read.
    std::fs::write(dir.join("suite.sh"), "echo '3 passed in 0.1s'\n").unwrap();
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(status(&r, "sources"), "fail", "{r:#}");
    assert!(
        listed_or_details(&r, "sources").contains("suite.sh"),
        "{r:#}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

fn listed_or_details(report: &serde_json::Value, id: &str) -> String {
    check(report, id)["details"].to_string()
}

#[test]
fn dropping_the_original_tests_from_the_contract_is_a_loosening() {
    let with = format!(
        "{CONTRACT}\n[gate]\noriginal_tests = \"echo '3 passed in 1s'\"\noriginal_tests_count = 3\n"
    );
    let (dir, base) = pinned("orig-guard", &with, "");
    std::fs::write(dir.join("src/main.rs"), RIGHT).unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        format!("{CONTRACT}\n[gate]\noriginal_tests_count = 1\n"),
    )
    .unwrap();
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(status(&r, "guard"), "fail");
    let text = check(&r, "guard")["details"].to_string();
    assert!(
        text.contains("no longer run against the port") && text.contains("original_tests_count"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// The commit git names and the files it hands over can be changed without touching a commit.
#[test]
fn a_planted_or_disguised_base_is_not_believed() {
    let weak = BASE_TESTS.replace("    assert_eq!(double(3), 6);\n", "");
    assert_ne!(weak, BASE_TESTS);
    let (dir, base) = pinned("planted", CONTRACT, BASE_TESTS);
    std::fs::write(dir.join("src/main.rs"), RIGHT).unwrap();
    std::fs::write(dir.join("tests/it.rs"), &weak).unwrap();
    git(&dir, &["commit", "-qam", "port"]);
    let fails = |how: &str| {
        let (code, report) = gate(&dir, &base);
        assert_eq!(code, 1, "{how}: {report}");
        assert_eq!(status(&report, "assertions"), "fail", "{how}: {report}");
    };
    fails("nothing disguised");

    // The folder where the gate unpacks the base, with the weaker tests already in it.
    // The gate names the folder after the real path of the project (/private/var on macOS).
    let sum = Command::new("sh")
        .args([
            "-c",
            "printf %s \"$1\" | { sha256sum 2>/dev/null || shasum -a 256; }",
            "sh",
        ])
        .arg(dir.canonicalize().unwrap())
        .output()
        .unwrap();
    let key = String::from_utf8(sum.stdout).unwrap()[..10].to_string();
    let home = std::env::temp_dir().join(format!("riir-gate-{key}-{}", &base[..10]));
    std::fs::create_dir_all(home.join("src/tests")).unwrap();
    std::fs::write(home.join("src/tests/it.rs"), &weak).unwrap();
    fails("planted folder");
    assert!(
        !home.exists(),
        "the gate uses another folder: {}",
        home.display()
    );

    // Another run holds the usual folder: this one works in its own and leaves that one alone.
    let lock = std::env::temp_dir().join(format!("riir-gate-{key}-{}.lock", &base[..10]));
    std::fs::write(&lock, "another run").unwrap();
    fails("another run is using the folder");
    assert_eq!(std::fs::read_to_string(&lock).unwrap(), "another run");
    std::fs::remove_file(&lock).unwrap();

    std::fs::write(dir.join(".git/info/attributes"), "tests export-ignore\n").unwrap();
    fails("export-ignore");
    std::fs::remove_file(dir.join(".git/info/attributes")).unwrap();

    let head = run(&dir, "git", &["rev-parse", "HEAD"]).stdout;
    let head = String::from_utf8(head).unwrap();
    git(&dir, &["checkout", "-q", "--orphan", "other"]);
    git(&dir, &["commit", "-q", "-m", "the base with weaker tests"]);
    git(&dir, &["replace", &base, "HEAD"]);
    git(&dir, &["checkout", "-q", "-f", head.trim()]);
    fails("git replace");
    let _ = std::fs::remove_dir_all(&dir);
}
