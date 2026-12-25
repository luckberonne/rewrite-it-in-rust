//! End-to-end: small things that porting whole programs showed to be wrong.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn riir(dir: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("riir")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap(), text)
}

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-whole-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (file, text) in files {
        let path = dir.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

#[test]
fn the_directory_of_a_run_that_before_fills_is_not_a_path_of_the_project() {
    let contract = "[diff]\nold = \"ls\"\nnew = \"ls\"\ncwd = \"fresh\"\n\n[[diff.case]]\nname = \"a\"\nbefore = \"echo x > a\"\nargs = \"-l .\"\n";
    let dir = project("dot", &[("riir.toml", contract)]);
    let (code, text) = riir(&dir, &["diff"]);
    assert!(!text.contains("a path of the project"), "{text}");
    assert_eq!(code, 0, "{text}");
    // With nothing in it, it is still most likely the project that was meant.
    let empty = contract.replace("before = \"echo x > a\"\n", "");
    std::fs::write(dir.join("riir.toml"), empty).unwrap();
    let (code, text) = riir(&dir, &["diff"]);
    assert_ne!(code, 0, "{text}");
    assert!(text.contains("a path of the project"), "{text}");
}

#[test]
fn the_generator_is_told_where_the_project_is() {
    let dir = project(
        "root",
        &[
            (
                "riir.toml",
                "[diff]\nold = \"cat\"\nnew = \"cat\"\ncwd = \"fresh\"\ninputs = [\"cases\"]\n\n[diff.fuzz]\ngenerator = \"sh {root}/gen.sh\"\n",
            ),
            ("gen.sh", "echo \"seed $RIIR_SEED\"\n"),
            ("cases/a", "a\n"),
        ],
    );
    let (code, text) = riir(&dir, &["diff", "--fuzz", "5"]);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn the_licence_of_the_frozen_original_is_the_projects() {
    let dir = project(
        "licence",
        &[
            (
                "riir.toml",
                "[diff]\nold = \"a\"\nnew = \"b\"\n\n[gate]\noriginal = \"./original/\"\n",
            ),
            (
                "original/LICENSE",
                "Permission is hereby granted, free of charge, to any person\n",
            ),
            ("original/tool.py", "def f():\n    return 1\n"),
            ("src/lib.rs", ""),
        ],
    );
    let (code, text) = riir(&dir, &["plan", "."]);
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("No licence found"), "{text}");
    assert!(text.contains("original/LICENSE"), "{text}");
}

/// Dies with a traceback on every input, and prints where it is.
const DRIVER: &str = "#!/bin/sh\necho \"$0\"\necho 'Traceback (most recent call last):' >&2\necho '  File \"x.py\", line 1, in <module>' >&2\necho 'ValueError: no' >&2\nexit 1\n";

#[test]
fn self_check_says_which_case_and_what_is_compared() {
    let contract = "[diff]\nold = \"sh drive.sh\"\nnew = \"true\"\nstderr = \"strict\"\ninputs = [\"cases\"]\n\n[[diff.replace]]\npattern = \"(?s)Traceback.*\"\nwith = \"\"\noutput = \"stderr\"\n\n[[diff.case]]\nname = \"first one\"\n";
    let dir = project(
        "selfcheck",
        &[
            ("riir.toml", contract),
            ("drive.sh", DRIVER),
            ("cases/a", "a\n"),
        ],
    );
    let (_, text) = riir(&dir, &["diff", "--self-check"]);
    assert!(text.contains("such as that of case `"), "{text}");
    assert!(!text.contains("Its stderr is not compared"), "{text}");
    assert!(text.contains("what the rules leave of stderr"), "{text}");
}

#[test]
fn an_input_that_takes_both_over_a_limit_is_kept() {
    let slow = "case $(cat) in *a*) sleep 5 ;; esac";
    let dir = project(
        "limit",
        &[
            (
                "riir.toml",
                &format!(
                    "[diff]\nold = '{slow}'\nnew = '{slow}'\ntimeout = 0.5\nruns = 1\ninputs = [\"cases\"]\n\n[diff.fuzz]\ngenerator = 'echo \"a $RIIR_SEED\"'\n"
                ),
            ),
            ("cases/b", "b\n"),
        ],
    );
    let (_, text) = riir(&dir, &["diff", "--fuzz", "4", "--seed", "1"]);
    let at = text
        .find("is kept at `")
        .unwrap_or_else(|| panic!("{text}"));
    let path = text[at + 12..].split('`').next().unwrap();
    assert!(dir.join(path).is_file(), "{path}: {text}");
}
