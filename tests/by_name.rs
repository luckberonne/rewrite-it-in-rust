//! End-to-end: outputs that differ only in the name the program was called by.
#![cfg(unix)]

use serde_json::Value;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

/// Two copies of a program that names itself in its error message, as getopt does.
fn project(name: &str, extra: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-by-name-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "x\n").unwrap();
    for (file, tail) in [("tool", ""), ("tool-mixed", extra)] {
        let path = dir.join(file);
        std::fs::write(
            &path,
            format!("#!/bin/sh\necho \"$0: invalid option -- x\" >&2\necho out{tail}\n"),
        )
        .unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }
    dir
}

fn diff(dir: &Path, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("diff")
        .args([
            "--old",
            "./tool {}",
            "--new",
            "./tool-mixed {}",
            "--inputs",
            "corpus",
            "--runs",
            "1",
        ])
        .args(extra)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn json(dir: &Path, extra: &[&str]) -> Value {
    let out = diff(dir, &[extra, &["--json"]].concat());
    serde_json::from_slice(&out.stdout).unwrap()
}

#[test]
fn stderr_that_differs_only_by_name_says_so_and_suggests_the_narrowest_mask() {
    let dir = project("stderr", "");
    let text = String::from_utf8_lossy(&diff(&dir, &[]).stdout).into_owned();
    assert!(
        text.contains("differ only in the name the program was called by"),
        "{text}"
    );
    assert!(
        text.contains("pattern = '\\./tool\\-mixed|\\./tool'"),
        "{text}"
    );
    assert!(text.contains("output = \"stderr\""), "{text}");
    assert!(text.contains("case = \"corpus/a.txt\""), "{text}");
    let r = json(&dir, &[]);
    assert_eq!(r["by_name"]["cases"], 1, "{r}");
    assert_eq!(r["cases"][0]["by_name"]["stream"], "stderr", "{r}");
}

#[test]
fn a_failing_case_that_differs_only_by_name_says_so_too() {
    let dir = project("failing", "");
    let r = json(&dir, &["--compare-stderr"]);
    assert_eq!(r["failed"], 1, "{r}");
    assert_eq!(r["cases"][0]["by_name"]["old"], "./tool", "{r}");
}

#[test]
fn the_suggested_mask_makes_the_case_match() {
    let dir = project("mask", "");
    let r = json(&dir, &[]);
    let s = &r["by_name"]["suggestion"];
    let toml = format!(
        "[diff]\nold = \"./tool {{}}\"\nnew = \"./tool-mixed {{}}\"\ninputs = [\"corpus\"]\nruns = 1\nstderr = \"strict\"\n\
         [[diff.replace]]\npattern = '{}'\nwith = \"{}\"\noutput = \"{}\"\n",
        s["pattern"].as_str().unwrap(),
        s["with"].as_str().unwrap(),
        s["only_output"].as_str().unwrap()
    );
    std::fs::write(dir.join("riir.toml"), toml).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["diff", "--json"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (r["matched"].as_u64(), r["failed"].as_u64()),
        (Some(1), Some(0)),
        "{r}"
    );
}

#[test]
fn another_difference_next_to_the_name_is_not_called_a_name() {
    let dir = project("more", "; echo more >&2");
    let r = json(&dir, &["--compare-stderr"]);
    assert_eq!(r["failed"], 1, "{r}");
    assert!(r["cases"][0]["by_name"].is_null(), "{r}");
    assert!(r["by_name"].is_null(), "{r}");
}
