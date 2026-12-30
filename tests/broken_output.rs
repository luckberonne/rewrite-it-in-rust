//! End-to-end: `broken_output`, what the port does when its output goes nowhere.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn project(name: &str, new: &str, more: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-broken-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "a line\n").unwrap();
    std::fs::write(dir.join("corpus/long.txt"), "a line\n".repeat(50)).unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        format!(
            "[diff]\nold = \"cat {{}}\"\nnew = \"{new}\"\ninputs = [\"corpus\"]\nruns = 1\n{more}"
        ),
    )
    .unwrap();
    dir
}

fn diff(dir: &Path, args: &[&str]) -> (i32, serde_json::Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["diff", "--json"])
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let report = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    (out.status.code().unwrap(), report)
}

#[test]
fn a_port_that_does_as_the_original_passes_and_the_report_says_what_was_tried() {
    let dir = project("same", "cat {}", "broken_output = [\"closed\", \"full\"]\n");
    let (code, r) = diff(&dir, &[]);
    assert_eq!(code, 0, "{r}");
    assert_eq!(r["broken_output"]["tried"][0], "closed", "{r}");
    // The case that prints the most.
    assert_eq!(r["broken_output"]["case"], "corpus/long.txt", "{r}");
    assert_eq!(r["total"], 2, "{r}");
    // Part of the cases says nothing about it.
    let (_, r) = diff(&dir, &["--case", "*a.txt"]);
    assert!(r["broken_output"].is_null(), "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_port_that_complains_when_nobody_reads_fails() {
    let dir = project("noisy", "cat {} || echo lost >&2", "");
    let (code, _) = diff(&dir, &[]);
    assert_eq!(code, 0, "nobody asked");
    let (code, r) = diff(&dir, &["--broken-output"]);
    assert_eq!(code, 1, "{r}");
    let case = &r["cases"][2];
    assert_eq!(case["input"], "[broken output] closed", "{r}");
    let problem = case["problems"][0].as_str().unwrap();
    assert!(
        problem.contains("SIGPIPE") && problem.contains("lost"),
        "{r}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
#[cfg(target_os = "linux")]
fn a_port_that_hides_a_full_disk_fails() {
    let dir = project(
        "hides",
        "cat {} 2>/dev/null; true",
        "broken_output = [\"full\"]\ncwd = \"fresh\"\nbefore = \"echo ready\"\n",
    );
    let (code, r) = diff(&dir, &[]);
    assert_eq!(code, 1, "{r}");
    assert_eq!(r["failed"], 1, "{r}");
    let problem = r["cases"][2]["problems"][0].as_str().unwrap();
    assert!(problem.contains("new says that all went well"), "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_an_output_nothing_is_tried_and_it_says_so() {
    let dir = project("empty", "true {}", "broken_output = [\"closed\"]\n");
    let (_, r) = diff(&dir, &["--old", "true {}"]);
    assert_eq!(
        r["broken_output"]["tried"].as_array().unwrap().len(),
        0,
        "{r}"
    );
    assert!(
        !r["broken_output"]["skipped"][0]
            .as_str()
            .unwrap()
            .is_empty()
    );
    let _ = std::fs::remove_dir_all(&dir);
}
