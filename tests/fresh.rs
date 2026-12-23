//! End to end: every run in a directory of its own (`cwd = "fresh"`), with a fixture and `{root}`.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn riir(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("riir")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

fn json(dir: &Path, args: &[&str]) -> serde_json::Value {
    let out = riir(dir, &[&["diff", "--json"], args].concat());
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&out)))
}

fn project(name: &str, contract: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-fresh-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("fixture")).unwrap();
    std::fs::write(dir.join("fixture/seed.txt"), "seed\n").unwrap();
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    dir
}

/// Both write `notes.txt` in the directory where they run; the port writes the wrong text.
const WRITES: &str = r#"[diff]
old = "echo hi > notes.txt; echo done"
new = "echo ho > notes.txt; echo done"
cwd = "fresh"
runs = 2

[[diff.case]]
name = "write"
"#;

#[test]
fn the_files_each_program_writes_where_it_runs_are_compared() {
    let dir = project("compare", WRITES);
    let out = json(&dir, &[]);
    assert_eq!(out["failed"], 1, "{out}");
    let shown = out["cases"][0]["problems"].to_string();
    assert!(shown.contains("notes.txt"), "{shown}");
    // Nothing is left in the project.
    assert!(!dir.join("notes.txt").exists());
}

#[test]
fn a_program_that_writes_the_same_file_matches() {
    let contract = WRITES.replace("echo ho", "echo hi");
    let dir = project("same", &contract);
    let out = riir(&dir, &["diff"]);
    assert!(out.status.success(), "{}", text(&out));
}

#[test]
fn a_run_does_not_see_what_the_one_before_left() {
    // Without a fresh directory the second run would find the file of the first.
    let contract = r#"[diff]
old = "test -e marker && echo seen || echo clean; touch marker"
new = "test -e marker && echo seen || echo clean; touch marker"
cwd = "fresh"
runs = 3

[[diff.case]]
name = "a"
[[diff.case]]
name = "b"
"#;
    let dir = project("isolated", contract);
    let out = riir(&dir, &["diff"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        !text(&out).contains("changes between runs"),
        "{}",
        text(&out)
    );
}

#[test]
fn the_fixture_is_copied_in_and_never_modified() {
    let contract = r#"[diff]
old = "cat seed.txt; echo old >> seed.txt"
new = "cat seed.txt; echo old >> seed.txt"
cwd = "fresh"
fixture = "fixture"

[[diff.case]]
name = "reads"
"#;
    let dir = project("fixture", contract);
    let out = riir(&dir, &["diff"]);
    assert!(out.status.success(), "{}", text(&out));
    assert_eq!(
        std::fs::read_to_string(dir.join("fixture/seed.txt")).unwrap(),
        "seed\n"
    );
    // A port that edits the copy differently is a difference.
    let other = contract.replace(
        "new = \"cat seed.txt; echo old",
        "new = \"cat seed.txt; echo new",
    );
    std::fs::write(dir.join("riir.toml"), other).unwrap();
    let out = json(&dir, &[]);
    assert_eq!(out["failed"], 1, "{out}");
    assert!(out["cases"][0]["problems"].to_string().contains("seed.txt"));
}

#[test]
fn root_stands_for_the_project() {
    let contract = r#"[diff]
old = "sh {root}/tool.sh"
new = "sh {root}/tool.sh"
cwd = "fresh"

[[diff.case]]
name = "a"
"#;
    let dir = project("root", contract);
    std::fs::write(dir.join("tool.sh"), "echo ran\n").unwrap();
    let out = riir(&dir, &["diff"]);
    assert!(out.status.success(), "{}", text(&out));
}

#[test]
fn a_relative_path_of_the_project_is_explained_instead_of_matching() {
    let contract = r#"[diff]
old = "sh tool.sh"
new = "sh tool.sh"
cwd = "fresh"

[[diff.case]]
name = "a"
"#;
    let dir = project("relative", contract);
    std::fs::write(dir.join("tool.sh"), "echo ran\n").unwrap();
    let out = riir(&dir, &["diff"]);
    assert!(!out.status.success());
    let shown = text(&out);
    assert!(shown.contains("{root}/tool.sh"), "{shown}");
}

#[test]
fn a_fixture_without_a_fresh_directory_is_an_error() {
    let contract = "[diff]\nold = \"true\"\nnew = \"true\"\nfixture = \"fixture\"\n[[diff.case]]\nname = \"a\"\n";
    let dir = project("lonely", contract);
    let out = riir(&dir, &["diff"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("cwd = \"fresh\""), "{}", text(&out));
}

#[test]
fn input_paths_still_work_from_the_new_directory() {
    let contract = r#"[diff]
old = "cat {}"
new = "cat {}"
cwd = "fresh"
inputs = ["corpus"]
"#;
    let dir = project("input", contract);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "hello\n").unwrap();
    let out = riir(&dir, &["diff"]);
    assert!(out.status.success(), "{}", text(&out));
}

#[test]
fn jobs_give_each_case_its_own_directory() {
    let contract = r#"[diff]
old = "echo $RIIR_ROOT >/dev/null; echo x > f; ls"
new = "echo x > f; ls"
cwd = "fresh"

[[diff.case]]
name = "a"
[[diff.case]]
name = "b"
[[diff.case]]
name = "c"
"#;
    let dir = project("jobs", contract);
    let out = riir(&dir, &["diff", "--jobs", "3"]);
    assert!(out.status.success(), "{}", text(&out));
}

#[test]
fn a_recording_of_a_fresh_directory_notices_a_changed_fixture() {
    let contract = r#"[diff]
old = "cat seed.txt; echo more >> seed.txt"
new = "cat seed.txt; echo more >> seed.txt"
cwd = "fresh"
fixture = "fixture"
old_recorded = "original.jsonl"

[[diff.case]]
name = "reads"
"#;
    let dir = project("recorded", contract);
    let out = riir(&dir, &["diff", "--save-old", "original.jsonl"]);
    assert!(out.status.success(), "{}", text(&out));
    let out = riir(&dir, &["diff"]);
    assert!(out.status.success(), "{}", text(&out));
    std::fs::write(dir.join("fixture/seed.txt"), "other\n").unwrap();
    let out = riir(&dir, &["diff"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("fixture"), "{}", text(&out));
}
