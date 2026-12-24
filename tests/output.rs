//! End-to-end: line endings, differences nobody can see on a terminal, and masks that mask nothing.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn project(name: &str, contract: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-output-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    dir
}

fn riir(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("diff")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn json(dir: &Path, args: &[&str]) -> Value {
    let out = riir(dir, &[&["--json"], args].concat());
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
}

/// One case where the programs print these strings (as `printf` reads them).
fn printing(old: &str, new: &str, rules: &str) -> String {
    format!(
        "[diff]\nold = '''printf '{old}' '''\nnew = '''printf '{new}' '''\nruns = 1\n{rules}\n[[diff.case]]\nname = 'x'\n"
    )
}

#[test]
fn line_endings_can_differ_without_hiding_blanks() {
    let dir = project("crlf", &printing(r"a\r\nb\r\n", r"a\nb\n", ""));
    let r = json(&dir, &[]);
    assert_eq!(r["failed"], 1);
    // The carriage return used to move the cursor and hide the difference.
    assert_eq!(r["cases"][0]["first_diff"]["old"], r"a\r", "{r}");
    let r = json(&dir, &["--ignore-crlf"]);
    assert_eq!(r["matched"], 1, "{r}");
    assert_eq!(r["comparison"]["rules"][0]["rule"], "ignore_crlf", "{r}");
    assert_eq!(r["comparison"]["rules"][0]["needed_by"], 1, "{r}");

    let rule = "ignore_crlf = true";
    for (old, new, same) in [
        (r"a\r\n", r"a\n", true),
        (r"a \r\n", r"a\n", false),
        (r"a\r\r\n", r"a\n", false),
        (r"a\rb\n", r"a\nb\n", false),
        // No newline after it: not a line ending.
        (r"a\r", r"a", false),
        (r"a\n\n", r"a\n", false),
    ] {
        std::fs::write(dir.join("riir.toml"), printing(old, new, rule)).unwrap();
        assert_eq!(json(&dir, &[])["cases"][0]["ok"], same, "{old} {new}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn binary_output_is_shown_in_hexadecimal() {
    let dir = project(
        "binary",
        &printing(r"\000\001AB\n\002\003", r"\000\001AB\n\002\004\005", ""),
    );
    let r = json(&dir, &[]);
    let case = &r["cases"][0];
    assert_eq!(case["problems"][0], "stdout differs at byte 6", "{r}");
    let d = &case["first_diff"];
    assert_eq!(d["offset"], 6);
    assert_eq!(d["old"], "7 bytes, from byte 6: 03", "{r}");
    assert_eq!(d["new"], "8 bytes, from byte 6: 04 05", "{r}");

    std::fs::write(
        dir.join("riir.toml"),
        printing(r"\000\001", r"\000\001\n\002", ""),
    )
    .unwrap();
    let r = json(&dir, &[]);
    let d = &r["cases"][0]["first_diff"];
    assert_eq!(d["old"], "2 bytes, ends before byte 2", "{r}");
    assert_eq!(d["new"], "4 bytes, from byte 2: 0a 02", "{r}");
    let xml = dir.join("r.xml");
    riir(&dir, &["--junit", xml.to_str().unwrap()]);
    let xml = std::fs::read_to_string(&xml).unwrap();
    assert!(xml.contains("stdout byte 2"), "{xml}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn differences_can_be_seen() {
    let long = "x".repeat(300);
    let dir = project("visible", "");
    for (old, new, shown_old, shown_new) in [
        (
            r"\033[31mred\033[0m\n",
            r"red\n",
            r"\u{1b}[31mred\u{1b}[0m",
            "red",
        ),
        (r"a\tb\n", r"a  b\n", r"a\tb", "a  b"),
        (r"total \n", r"total\n", r"total\x20", "total"),
        (r"\357\273\277id\n", r"id\n", r"\u{feff}id", "id"),
        (r"corazón\n", r"corazon\n", "corazón", "corazon"),
        // Past the part of a long line that fits.
        (
            &format!("{long}1{long}\\n"),
            &format!("{long}2{long}\\n"),
            &format!("…{}1{}…", "x".repeat(40), "x".repeat(119)),
            &format!("…{}2{}…", "x".repeat(40), "x".repeat(119)),
        ),
    ] {
        std::fs::write(dir.join("riir.toml"), printing(old, new, "")).unwrap();
        let r = json(&dir, &[]);
        let d = &r["cases"][0]["first_diff"];
        assert_eq!(d["old"], shown_old, "{r}");
        assert_eq!(d["new"], shown_new, "{r}");
        assert!(d.get("offset").is_none(), "{r}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_mask_that_matches_nothing_is_probably_a_typo() {
    let rules = r"
replace = [
  { pattern = '\d+ ms', with = '<time>' },
  { pattern = '<time> total', with = '<total>' },
  { pattern = '\d+ msec', with = '<time>' },
]
";
    let dir = project("unused", &printing(r"5 ms total\n", r"7 ms total\n", rules));
    let r = json(&dir, &[]);
    assert_eq!(r["matched"], 1, "{r}");
    // The second one matches what the first leaves behind.
    assert_eq!(r["unused_replace"], serde_json::json!([r"\d+ msec"]), "{r}");
    let shown = String::from_utf8(riir(&dir, &[]).stdout).unwrap();
    assert!(shown.contains(r"`\d+ msec` matched nothing"), "{shown}");
    let md = String::from_utf8(riir(&dir, &["--markdown"]).stdout).unwrap();
    assert!(md.contains(r"`\d+ msec` matched nothing"), "{md}");

    // It matches in a case that differs: not a typo.
    std::fs::write(
        dir.join("riir.toml"),
        printing(
            r"5 ms\n",
            r"none\n",
            "replace = [{ pattern = 'ms', with = 's' }]",
        ),
    )
    .unwrap();
    assert_eq!(json(&dir, &[])["unused_replace"], serde_json::json!([]));
    // Part of the contract: the output it is for may be in a case that did not run.
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = 'echo'\nnew = 'echo'\nruns = 1\nreplace = [{ pattern = '\\d+ ms', with = 't' }]\n[[diff.case]]\nname = 'a'\nargs = 'done'\n[[diff.case]]\nname = 'b'\nargs = '5 ms'\n",
    )
    .unwrap();
    let r = json(&dir, &["--case", "a"]);
    assert_eq!(
        (&r["matched"], &r["partial"]["not_run"]),
        (&1.into(), &1.into())
    );
    assert_eq!(r["unused_replace"], serde_json::json!([]), "{r}");
    // Nothing was printed, so nobody can tell.
    std::fs::write(
        dir.join("riir.toml"),
        printing("", "", "replace = [{ pattern = 'ms', with = 's' }]"),
    )
    .unwrap();
    assert_eq!(json(&dir, &[])["unused_replace"], serde_json::json!([]));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Generated inputs go by the name of the case they come from: an entry for `fuzz:*` never applies,
/// and the warning says why.
#[test]
fn a_mask_for_generated_cases_is_told_how_they_are_named() {
    let dir = project(
        "scoped-fuzz",
        "[diff]\nold = 'cat {}'\nnew = 'cat {}'\ninputs = ['corpus']\nruns = 1\nreplace = [{ pattern = 'o', with = '0', case = 'fuzz:*' }]\n",
    );
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "some words to mutate\n").unwrap();
    let shown = String::from_utf8(riir(&dir, &["--fuzz", "20"]).stdout).unwrap();
    assert!(shown.contains("`o in fuzz:*` matched nothing"), "{shown}");
    assert!(
        shown.contains("goes by the name of the case it was made from"),
        "{shown}"
    );
    // Another scope that matches nothing is a typo, as before.
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = 'cat {}'\nnew = 'cat {}'\ninputs = ['corpus']\nruns = 1\nreplace = [{ pattern = 'o', with = '0', case = 'corpus/none*' }]\n",
    )
    .unwrap();
    let shown = String::from_utf8(riir(&dir, &[]).stdout).unwrap();
    assert!(shown.contains("matched nothing"), "{shown}");
    assert!(!shown.contains("made from"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}
