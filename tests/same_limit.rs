//! End-to-end: both programs go over the same limit. Nothing was compared.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-same-limit-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "x\n").unwrap();
    dir
}

fn diff(dir: &Path, old: &str, new: &str, extra: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("diff")
        .args([
            "--old", old, "--new", new, "--inputs", "corpus", "--runs", "1",
        ])
        .args([
            "--timeout",
            if extra.contains(&"--slow") {
                "20"
            } else {
                "0.5"
            },
        ])
        .args(extra.iter().filter(|a| **a != "--slow"))
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
}

#[test]
fn both_timing_out_is_not_a_difference_and_not_parity() {
    let dir = project("timeout");
    let out = diff(&dir, "yes {}", "yes {}", &[]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(3), "{text}");
    assert!(text.contains("0 differ"), "{text}");
    assert!(text.contains("1 not compared"), "{text}");
    assert!(text.contains("same limit"), "{text}");
    assert!(!text.contains("Parity holds"), "{text}");
    let r = json(&diff(&dir, "yes {}", "yes {}", &["--json"]));
    assert_eq!(r["limited"], 1, "{r}");
    assert_eq!(r["failed"], 0, "{r}");
    assert_eq!(r["matched"], 0, "{r}");
    assert!(r["cases"][0]["limit"].as_str().unwrap().contains("timeout"));
}

#[test]
fn both_printing_too_much_is_not_compared_either() {
    let dir = project("flood");
    // `head -c` ends the flood well after the cap, so no timeout is involved.
    let flood = "sh -c 'head -c 20000000 /dev/zero' {}";
    let out = diff(&dir, flood, flood, &["--slow"]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(3), "{text}");
    assert!(text.contains("16 MiB"), "{text}");
}

#[test]
fn a_limit_on_one_side_only_is_still_a_difference() {
    let dir = project("one-side");
    let out = diff(&dir, "echo {}", "yes {}", &[]);
    assert_eq!(out.status.code(), Some(1));
    let r = json(&diff(&dir, "echo {}", "yes {}", &["--json"]));
    assert_eq!(r["limited"], 0, "{r}");
    assert_eq!(r["failed"], 1, "{r}");
}

#[test]
fn a_real_difference_next_to_a_limit_still_fails_the_run() {
    let dir = project("mixed");
    std::fs::write(dir.join("corpus/b.txt"), "y\n").unwrap();
    let old = "sh -c 'case $0 in *a.txt) yes;; *) echo one;; esac' {}";
    let new = "sh -c 'case $0 in *a.txt) yes;; *) echo two;; esac' {}";
    let r = json(&diff(&dir, old, new, &["--json"]));
    assert_eq!(
        (r["limited"].as_u64(), r["failed"].as_u64()),
        (Some(1), Some(1)),
        "{r}"
    );
}

#[test]
fn fuzz_does_not_blame_the_port_for_limits() {
    let dir = project("fuzz");
    let out = diff(&dir, "yes {}", "yes {}", &["--fuzz", "3", "--json"]);
    let r = json(&out);
    assert_eq!(r["failed"], 0, "{r}");
    assert_eq!(r["fuzz"]["failed"], 0, "{r}");
    assert!(r["fuzz"]["limited"].as_u64().unwrap() > 0, "{r}");
    assert_eq!(out.status.code(), Some(3));
    assert!(r["fuzz"]["findings"].is_null(), "{r}");
}

#[test]
fn status_does_not_say_parity_holds_after_a_run_that_compared_nothing() {
    let dir = project("status");
    let out = diff(&dir, "yes {}", "yes {}", &["--record"]);
    assert_eq!(out.status.code(), Some(3));
    let status = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("status")
        .current_dir(&dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&status.stdout);
    assert!(!text.contains("Parity holds"), "{text}");
    assert!(text.contains("not parity"), "{text}");
}
