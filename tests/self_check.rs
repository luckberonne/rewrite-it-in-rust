//! End to end: `diff --self-check` and an original that dies instead of answering.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn check(dir: &Path, fuzz: &str) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args([
            "riir",
            "diff",
            "--self-check",
            "--fuzz",
            fuzz,
            "--seed",
            "7",
        ])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.code(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

/// An original that runs `dies` on an input with neither `uno` nor `tres`.
fn project(name: &str, dies: &str, rules: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-self-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    let write = |file: &str, content: String| std::fs::write(dir.join(file), content).unwrap();
    write("corpus/a.txt", "uno\ndos\n".into());
    write("corpus/b.txt", "tres\n".into());
    write(
        "old.sh",
        format!("if grep -q -e uno -e tres \"$1\"; then cat \"$1\"; else {dies}; fi\n"),
    );
    write(
        "riir.toml",
        format!("[diff]\nold = 'sh old.sh {{}}'\nnew = 'port {{}}'\ninputs = ['corpus']\n{rules}"),
    );
    dir
}

const TRACE: &str = "printf 'Traceback (most recent call last):\\n  File \"d.py\", line 2\\nKeyError: 1\\n' >&2; exit 1";

#[test]
fn a_traceback_that_is_the_same_every_time_fails() {
    let dir = project("strict", TRACE, "stderr = 'strict'\n");
    let (code, shown) = check(&dir, "60");
    assert_eq!(code, Some(1), "{shown}");
    assert!(
        shown.contains("the original dies on 0 case(s) and "),
        "{shown}"
    );
    assert!(shown.contains("a Python traceback: KeyError: 1"), "{shown}");
    assert!(shown.contains("stderr = \"warn\""), "{shown}");
    assert!(!shown.contains("in two ways"), "{shown}");
    // The command it gives runs the original into the same crash.
    let replay = shown
        .lines()
        .find_map(|l| l.trim().strip_prefix("replay: "));
    let out = Command::new("sh")
        .args(["-c", replay.expect(&shown)])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("KeyError"),
        "{replay:?}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_contract_that_does_not_compare_the_trace_passes() {
    // Not compared at all, or taken out by a rule of the contract.
    let masked = "stderr = 'strict'\n[[diff.replace]]\noutput = 'stderr'\npattern = '(?s)Traceback.*'\nwith = 'crash'\n";
    for (name, rules) in [("warn", ""), ("masked", masked)] {
        let dir = project(name, TRACE, rules);
        let (code, shown) = check(&dir, "60");
        assert_eq!(code, Some(0), "{shown}");
        // Under `strict` only the trace is left out, and the report must not say more.
        let said = match name {
            "warn" => "Its stderr is not compared",
            _ => "what the rules leave of stderr",
        };
        assert!(shown.contains(said), "{shown}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_case_that_dies_is_named_until_the_contract_accepts_it() {
    let dir = project("case", TRACE, "stderr = 'strict'\n");
    std::fs::write(dir.join("corpus/c.txt"), "boom\n").unwrap();
    let (code, shown) = check(&dir, "1");
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("(case `corpus/c.txt`)"), "{shown}");
    assert!(shown.contains("replay: sh old.sh corpus/c.txt"), "{shown}");
    let accept = "stderr = 'strict'\n[[diff.accept]]\ncase = 'corpus/c.txt'\nreason = 'the original raises'\n";
    let dir = project("accepted", TRACE, accept);
    std::fs::write(dir.join("corpus/c.txt"), "boom\n").unwrap();
    // Seeds that keep their word, so that nothing generated dies.
    let (code, shown) = check(&dir, "1");
    assert!(!shown.contains("(case `corpus/c.txt`)"), "{shown}");
    assert!(code == Some(0) || shown.contains("0 case(s)"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_output_with_the_path_of_the_original_is_pointed_out() {
    let dir = project(
        "own-path",
        "echo \"usage: $0 FILE\" >&2; exit 2",
        "stderr = 'strict'\n",
    );
    std::fs::create_dir_all(dir.join("original")).unwrap();
    std::fs::rename(dir.join("old.sh"), dir.join("original/old.sh")).unwrap();
    let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    let toml = toml.replace("sh old.sh", "sh original/old.sh");
    std::fs::write(dir.join("riir.toml"), &toml).unwrap();
    let (code, shown) = check(&dir, "60");
    assert_eq!(code, Some(0), "{shown}");
    let says = "prints its own path `original/old.sh`";
    assert!(shown.contains(says), "{shown}");
    // Mapped, as the note says, it is nothing to worry about.
    let mapped =
        format!("{toml}[[diff.replace]]\npattern = 'original/old\\.sh|port'\nwith = 'PROG'\n");
    std::fs::write(dir.join("riir.toml"), mapped).unwrap();
    let (_, shown) = check(&dir, "60");
    assert!(!shown.contains(says), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_error_message_is_not_a_crash() {
    let dir = project(
        "message",
        "echo 'error: nothing to read' >&2; exit 1",
        "stderr = 'strict'\n",
    );
    let (code, shown) = check(&dir, "60");
    assert_eq!(code, Some(0), "{shown}");
    assert!(!shown.contains("dies on"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_signal_on_a_generated_input_is_a_crash_whatever_is_compared() {
    let dir = project("signal", "kill -SEGV $$", "");
    let (code, shown) = check(&dir, "60");
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("signal 11"), "{shown}");
    assert!(
        shown.contains("a port cannot be asked to die of a signal"),
        "{shown}"
    );
    // Only generated inputs die: an entry for one case would be no way out.
    assert!(!shown.contains("[[diff.accept]]"), "{shown}");
    assert!(!shown.contains("in two ways"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn fuzzing_a_case_without_a_file_says_that_case_picked_none() {
    let dir = project(
        "pick",
        "exit 1",
        "[[diff.case]]\nname = 'bare'\nargs = 'x'\n",
    );
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args([
            "riir",
            "diff",
            "--new",
            "sh old.sh {}",
            "--fuzz",
            "3",
            "--case",
            "bare",
        ])
        .current_dir(&dir)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(said.contains("among those `--case` picks"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Lines of stderr, printed by the original before it fails.
fn prints(lines: &[&str]) -> String {
    let lines: Vec<String> = lines.iter().map(|l| format!("'{l}'")).collect();
    format!("printf '%s\\n' {} >&2; exit 1", lines.join(" "))
}

#[test]
fn croak_and_a_thrown_text_are_crashes() {
    let croak = prints(&[
        "bad input at p.pl line 2.",
        "\tmain::f() called at p.pl line 2",
    ]);
    let thrown = prints(&[
        "/w/t.js:1",
        "throw \"bad input\"",
        "^",
        "bad input",
        "(Use `node --trace-uncaught ...` to show where the exception was thrown)",
        "",
        "Node.js v22.24.0",
    ]);
    for (name, dies) in [("croak", croak), ("thrown", thrown)] {
        let dir = project(name, &dies, "stderr = 'strict'\n");
        let (code, shown) = check(&dir, "60");
        assert_eq!(code, Some(1), "{shown}");
        assert!(shown.contains("bad input"), "{shown}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn what_only_looks_like_a_trace_passes() {
    let at_line = prints(&["config error at settings.ini line 3."]);
    let linter = prints(&["warning: unused", "    at app.js:3:9", "1 problem"]);
    let stack = prints(&["SyntaxError: bad JSON", "    at main (/w/n.js:3:8)"]);
    for (name, dies) in [("atline", at_line), ("linter", linter), ("estack", stack)] {
        let dir = project(name, &dies, "stderr = 'strict'\n");
        let (code, shown) = check(&dir, "60");
        assert_eq!(code, Some(0), "{shown}");
        assert!(!shown.contains("dies on"), "{shown}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn a_crash_that_the_contract_expects_passes_and_is_counted() {
    let dir = project(
        "expected",
        TRACE,
        "stderr = 'strict'\nexpected_crashes = ['KeyError: 1']\n",
    );
    let (code, shown) = check(&dir, "60");
    assert_eq!(code, Some(0), "{shown}");
    assert!(shown.contains("`expected_crashes`"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_data_file_of_the_command_is_not_the_path_of_the_original() {
    let dir = project(
        "data",
        "echo 'see conf.ini' >&2; exit 2",
        "stderr = 'strict'\n",
    );
    std::fs::write(dir.join("conf.ini"), "x\n").unwrap();
    let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    let toml = toml.replace("sh old.sh {}", "sh old.sh {} conf.ini");
    std::fs::write(dir.join("riir.toml"), toml).unwrap();
    let (code, shown) = check(&dir, "60");
    assert_eq!(code, Some(0), "{shown}");
    assert!(!shown.contains("prints its own path"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The command names a driver in one language; what it runs dies in another and it passes that on.
#[test]
fn a_crash_of_what_the_driver_runs_is_seen_whatever_the_drivers_language() {
    let go = prints(&["panic: boom", "", "goroutine 1 [running]:", "main.main()"]);
    let die = prints(&["boom at tool.pl line 1."]);
    let no_ending = prints(&["boom at original/dsf line 1."]);
    let bare = no_ending.clone();
    let cases = [
        ("go", go, "#!/usr/bin/env perl\ndie 'boom';\n"),
        ("die", die, "#!/usr/bin/env perl\ndie 'boom';\n"),
        ("shebang", no_ending, "#!/usr/bin/env perl\ndie 'boom';\n"),
        ("bare", bare, "use strict;\nmy $x = 1;\ndie 'boom';\n"),
    ];
    for (name, dies, script) in cases {
        let dir = project(name, &dies, "stderr = 'strict'\n");
        std::fs::create_dir_all(dir.join("original")).unwrap();
        std::fs::write(dir.join("original/dsf"), script).unwrap();
        // The command reads as Python: `sh` runs the file whatever its name.
        std::fs::rename(dir.join("old.sh"), dir.join("drive.py")).unwrap();
        let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
        let toml = toml.replace("sh old.sh", "sh drive.py");
        std::fs::write(dir.join("riir.toml"), toml).unwrap();
        let (code, shown) = check(&dir, "60");
        assert_eq!(code, Some(1), "{name}: {shown}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn the_path_of_the_original_is_seen_behind_what_comes_before_it() {
    let dir = project(
        "behind",
        "echo \"usage: $0 FILE\" >&2; exit 2",
        "stderr = 'strict'\n",
    );
    std::fs::rename(dir.join("old.sh"), dir.join("u.sh")).unwrap();
    let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    let toml = toml.replace("sh old.sh", "nice -n 5 sh -u u.sh");
    std::fs::write(dir.join("riir.toml"), toml).unwrap();
    let (_, shown) = check(&dir, "60");
    assert!(shown.contains("prints its own path `u.sh`"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}
