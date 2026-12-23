//! End-to-end: `cargo riir diff --accept CASE --reason "…"` writes the entry, and only the entry.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn riir(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("diff")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn accept(dir: &Path, case: &str, reason: &str) -> Output {
    riir(dir, &["--accept", case, "--reason", reason])
}

/// A project with two cases: `in/a.txt` and `in/b.txt`.
fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-accept-cmd-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    std::fs::write(dir.join("in/a.txt"), "a\n").unwrap();
    std::fs::write(dir.join("in/b.txt"), "b\n").unwrap();
    dir
}

const HEAD: &str = "# my contract\n[diff]\nold = \"echo 3 #\"\nnew = \"echo 2 #\"\ninputs = [\"in\"]\ntimeout = 1\n";

fn write(dir: &Path, body: &str) -> String {
    std::fs::write(dir.join("riir.toml"), body).unwrap();
    body.to_string()
}

fn read(dir: &Path) -> String {
    std::fs::read_to_string(dir.join("riir.toml")).unwrap()
}

/// Nothing but a failure, and the file as it was.
fn refused(dir: &Path, out: &Output, before: &str, why: &str) {
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(err.contains(why), "wanted `{why}` in {err}");
    assert_eq!(read(dir), before);
}

#[test]
fn appends_the_entry_and_the_contract_then_passes() {
    let dir = project("append");
    let before = write(&dir, &format!("{HEAD}# last words"));
    let out = accept(&dir, "in/a.txt", "prints 2, not 3");
    let shown = text(&out.stdout);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    // What is accepted comes before the entry.
    let (diff, block) = shown.split_once("Accepting this").unwrap();
    assert!(
        diff.contains("in/a.txt") && diff.contains("old: 3"),
        "{shown}"
    );
    assert!(block.contains("[[diff.accept]]"), "{shown}");
    let after = read(&dir);
    assert!(
        after.starts_with(&format!("{before}\n\n[[diff.accept]]\n")),
        "{after}"
    );
    assert!(after.contains("case = \"in/a.txt\"\nreason = \"prints 2, not 3\"\ndifference = \""));
    assert!(!after.ends_with('\n'), "no final newline was there");
    // The entry covers a.txt now, and b.txt still fails.
    let again = riir(&dir, &["--case", "in/a.txt"]);
    assert_eq!(again.status.code(), Some(3), "{}", text(&again.stdout));
    assert_eq!(riir(&dir, &[]).status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_second_case_goes_after_the_first_and_crlf_stays() {
    let dir = project("crlf");
    write(&dir, &HEAD.replace('\n', "\r\n"));
    for case in ["in/a.txt", "in/b.txt"] {
        let out = accept(&dir, case, "fine");
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    }
    let after = read(&dir);
    assert_eq!(after.matches("[[diff.accept]]").count(), 2);
    assert_eq!(
        after.matches('\n').count(),
        after.matches("\r\n").count(),
        "{after:?}"
    );
    assert_eq!(riir(&dir, &[]).status.code(), Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_that_ends_in_another_table_and_odd_text_still_parses() {
    let dir = project("table");
    let body = format!("{HEAD}[diff.env]\nLC_ALL = \"C\"\n");
    write(&dir, &body);
    let reason = "say \"hi\" \\ back\tslash\nnew line é";
    let out = accept(&dir, "in/a.txt", reason);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let after = read(&dir);
    assert!(
        after.starts_with(&format!("{body}\n[[diff.accept]]")),
        "{after}"
    );
    // The next run reads the reason back as it was given.
    let json = text(&riir(&dir, &["--json", "--case", "in/a.txt"]).stdout);
    assert!(
        json.contains(r#""accepted": "say \"hi\" \\ back\tslash\nnew line é""#),
        "{json}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn refuses_without_writing() {
    let dir = project("refuse");
    let before = write(&dir, HEAD);
    let out = accept(&dir, "in/zzz.txt", "x");
    refused(&dir, &out, &before, "no case matches");
    let out = accept(&dir, "in/a.txt", "  ");
    refused(&dir, &out, &before, "needs a --reason");
    let out = accept(&dir, "in/*", "x");
    refused(&dir, &out, &before, "takes one case");
    let out = riir(&dir, &["--accept", "in/a.txt"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(read(&dir), before);
    let out = riir(
        &dir,
        &["--accept", "in/a.txt", "--reason", "x", "--fuzz", "5"],
    );
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(read(&dir), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn refuses_what_matches_what_broke_and_what_is_accepted() {
    for (name, new, why) in [
        ("match", "echo 3", "matches"),
        ("crash", "echo 2; kill -SEGV $$", "did not run properly"),
        ("missing", "./does-not-exist", "did not run properly"),
        ("timeout", "sleep 5", "did not run properly"),
    ] {
        let dir = project(name);
        let before = write(&dir, &HEAD.replace("echo 2 #", &format!("{new} #")));
        let out = accept(&dir, "in/a.txt", "x");
        refused(&dir, &out, &before, why);
        let _ = std::fs::remove_dir_all(&dir);
    }
    let dir = project("twice");
    write(&dir, HEAD);
    assert_eq!(accept(&dir, "in/a.txt", "x").status.code(), Some(0));
    let before = read(&dir);
    let out = accept(&dir, "in/a.txt", "y");
    refused(&dir, &out, &before, "already accepted for this difference");
    // The port changes: the entry no longer covers it, and a second one would never be read.
    let moved = before.replace("echo 2 #", "echo 4 #");
    write(&dir, &moved);
    let out = accept(&dir, "in/a.txt", "y");
    refused(&dir, &out, &moved, "does not cover this difference");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn refuses_an_unstable_case() {
    let dir = project("unstable");
    let before = write(&dir, &HEAD.replace("echo 2 #", "echo $$ #"));
    let out = accept(&dir, "in/a.txt", "x");
    let err = text(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert!(
        err.contains("unstable") || err.contains("did not run properly"),
        "{err}"
    );
    assert_eq!(read(&dir), before);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn refuses_without_a_contract_or_with_one_it_cannot_extend() {
    let dir = project("none");
    let out = accept(&dir, "in/a.txt", "x");
    assert_eq!(out.status.code(), Some(2));
    assert!(
        text(&out.stderr).contains("there is no riir.toml"),
        "{}",
        text(&out.stderr)
    );
    assert!(!dir.join("riir.toml").exists());
    // `accept` written as an inline array cannot take a table.
    let before = write(
        &dir,
        &HEAD.replace("timeout = 1\n", "timeout = 1\naccept = []\n"),
    );
    let out = accept(&dir, "in/a.txt", "x");
    refused(&dir, &out, &before, "nothing was written");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_symlinked_contract_stays_a_link_and_leaves_no_temp_file() {
    let dir = project("link");
    std::fs::create_dir_all(dir.join("real")).unwrap();
    std::fs::write(dir.join("real/riir.toml"), HEAD).unwrap();
    std::os::unix::fs::symlink("real/riir.toml", dir.join("riir.toml")).unwrap();
    let out = accept(&dir, "in/a.txt", "x");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        dir.join("riir.toml")
            .symlink_metadata()
            .unwrap()
            .file_type()
            .is_symlink()
    );
    let real = std::fs::read_to_string(dir.join("real/riir.toml")).unwrap();
    assert!(real.contains("[[diff.accept]]"), "{real}");
    let names: Vec<_> = std::fs::read_dir(dir.join("real")).unwrap().collect();
    assert_eq!(names.len(), 1);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A rename over the file would replace it despite its read-only mark.
#[test]
fn a_read_only_contract_is_left_alone() {
    use std::os::unix::fs::PermissionsExt;
    let dir = project("readonly");
    let before = write(&dir, HEAD);
    let path = dir.join("riir.toml");
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o444)).unwrap();
    let out = accept(&dir, "in/a.txt", "prints 2, not 3");
    refused(&dir, &out, &before, "is read-only");
}

/// The contract guard sees the entry that --accept adds as a loosening.
#[test]
fn the_guard_reports_the_accepted_entry() {
    let dir = project("guard");
    write(&dir, HEAD);
    std::fs::copy(dir.join("riir.toml"), dir.join("base.toml")).unwrap();
    assert_eq!(accept(&dir, "in/a.txt", "prints 2").status.code(), Some(0));
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["guard", "--base-file", "base.toml"])
        .current_dir(&dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
    assert!(text(&out.stdout).contains("new accept for `in/a.txt`"));
}
