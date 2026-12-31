//! End-to-end: `[[diff.accept]]` covers a difference somebody looked at, not whatever breaks later.
#![cfg(unix)]

use serde_json::Value;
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

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn json(dir: &Path) -> Value {
    serde_json::from_slice(&riir(dir, &["--json"]).stdout).unwrap()
}

const REASON: &str = "counts hyphens twice (3 instead of 2)";

fn contract(dir: &Path, old: &str, new: &str, entry: &str) {
    // A busy machine can take seconds to write what a crash leaves.
    let timeout = if [old, new].iter().any(|c| c.contains("sleep")) {
        1
    } else {
        20
    };
    std::fs::write(
        dir.join("riir.toml"),
        format!(
            r#"
[diff]
old = '''{old} #'''
new = '''{new} #'''
inputs = ["in"]
timeout = {timeout}
[[diff.accept]]
case = "in/x.txt"
reason = "{REASON}"
{entry}
"#
        ),
    )
    .unwrap();
}

fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-accept-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    std::fs::write(dir.join("in/x.txt"), "a-b\n").unwrap();
    dir
}

/// What the report offers to pin the difference of the only case.
fn pin(dir: &Path) -> String {
    let r = json(dir);
    format!("difference = {}", r["cases"][0]["difference"].clone())
}

#[test]
fn a_port_that_breaks_is_never_accepted() {
    let dir = project("broken");
    for (new, why) in [
        ("echo oops; exit 101", "the port panics (exit 101)"),
        ("./does-not-exist", "new command not found"),
        ("echo 2; kill -SEGV $$", "the port crashes (signal 11)"),
        ("echo 2; kill -KILL $$", "the port crashes (signal 9)"),
        ("echo 2; exit 137", "the port was killed (exit 137)"),
        // The same through a shell that waits for the program.
        (
            "echo 2; sh -c 'kill -SEGV $$'; exit $?",
            "the port crashes (signal 11)",
        ),
        ("sleep 5", "new timed out"),
        ("echo $$", "new changes between runs"),
        ("head -c 17000000 /dev/zero", "new printed more than 16 MiB"),
    ] {
        contract(&dir, "echo 3", new, "");
        let out = riir(&dir, &[]);
        let shown = stdout(&out);
        assert_eq!(out.status.code(), Some(1), "{new}: {shown}");
        assert!(shown.contains(why), "{new}: {shown}");
        assert!(
            shown.contains("the accept entry does not cover this"),
            "{new}: {shown}"
        );
        let r = json(&dir);
        assert_eq!((&r["accepted"], &r["failed"]), (&0.into(), &1.into()));
        assert_eq!(r["stale_accepts"], serde_json::json!([]), "{new}");
        // Not even when pinned.
        contract(
            &dir,
            "echo 3",
            new,
            &pin(&dir).replace("null", "\"0123456789abcdef\""),
        );
        assert_eq!(riir(&dir, &[]).status.code(), Some(1), "{new}");
    }
    // Nor when it is the original that does not run.
    for old in ["./does-not-exist", "sleep 5"] {
        contract(&dir, old, "echo 2", "");
        assert_eq!(riir(&dir, &[]).status.code(), Some(1), "{old}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_accepted_difference_is_shown_next_to_its_reason() {
    let dir = project("shown");
    contract(&dir, "echo 3", "echo 2; exit 1", "");
    let now = "now: exit status differs: old 0, new 1; stdout differs at line 1 (`3` → `2`)";
    let xml = dir.join("r.xml");
    let out = riir(&dir, &["--junit", xml.to_str().unwrap()]);
    let shown = stdout(&out);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(shown.contains(REASON), "{shown}");
    assert!(shown.contains(now), "{shown}");
    let junit = std::fs::read_to_string(&xml).unwrap();
    assert!(junit.contains(now), "{junit}");
    let md = stdout(&riir(&dir, &["--markdown"]));
    assert!(md.contains(now), "{md}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pinned_entry_accepts_one_difference_only() {
    let dir = project("pinned");
    contract(&dir, "echo 3", "echo 2", "");
    let pin = pin(&dir);
    let shown = stdout(&riir(&dir, &[]));
    assert!(shown.contains(&pin), "ready to paste: {pin}\n{shown}");

    contract(&dir, "echo 3", "echo 2", &pin);
    let out = riir(&dir, &[]);
    assert_eq!(out.status.code(), Some(0), "{}", stdout(&out));
    assert!(!stdout(&out).contains("difference ="), "{}", stdout(&out));

    for (old, new) in [
        ("echo 3", "echo 1"),
        ("echo 3", "echo 2; exit 1"),
        ("echo 3", "echo 2; echo 2"),
        ("echo 3", "true"),
        ("echo 4", "echo 2"),
    ] {
        contract(&dir, old, new, &pin);
        let out = riir(&dir, &[]);
        let shown = stdout(&out);
        assert_eq!(out.status.code(), Some(1), "{new}: {shown}");
        assert!(
            shown.contains("differs in another way than the accepted one"),
            "{new}: {shown}"
        );
        // With the line to paste, should the new difference be fine as well.
        assert!(shown.contains(&self::pin(&dir)), "{new}: {shown}");
    }
    contract(&dir, "echo 3", "echo 2", "difference = \"typo\"");
    let out = riir(&dir, &[]);
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&out.stderr).contains("in/x.txt"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Fixing a crash of the original is a difference worth keeping, but only that one.
#[test]
fn a_crash_of_the_original_has_to_be_pinned() {
    let dir = project("original");
    contract(&dir, "kill -SEGV $$", "echo 2", "");
    let out = riir(&dir, &[]);
    let shown = stdout(&out);
    assert_eq!(out.status.code(), Some(1), "{shown}");
    assert!(
        shown.contains("the original crashes (signal 11)"),
        "{shown}"
    );
    let pin = pin(&dir);
    assert!(shown.contains(&pin), "{pin}\n{shown}");
    contract(&dir, "kill -SEGV $$", "echo 2", &pin);
    assert_eq!(riir(&dir, &[]).status.code(), Some(0));
    contract(&dir, "kill -ABRT $$", "echo 2", &pin);
    assert_eq!(riir(&dir, &[]).status.code(), Some(1));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Rules that let outputs match do not move the pin.
#[test]
fn masked_and_tolerated_text_is_not_part_of_the_pin() {
    let dir = project("masked");
    let rules = |ms: &str, pi: &str, last: &str| {
        contract(
            &dir,
            "echo took 1 ms; echo 3.14159; echo 3",
            &format!("echo took {ms} ms; echo {pi}; echo {last}"),
            "",
        );
        let text = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
        let rules = "timeout = 20\nfloat_tolerance = 1e-3\nreplace = [{ pattern = '\\d+ ms', with = '_' }]\n";
        std::fs::write(dir.join("riir.toml"), text.replace("timeout = 20\n", rules)).unwrap();
        self::pin(&dir)
    };
    let pinned = rules("5", "3.14160", "2");
    assert_eq!(pinned, rules("9", "3.1417", "2"));
    assert_ne!(pinned, rules("5", "3.14160", "1"));
    assert_ne!(pinned, rules("5", "3.2", "2"));
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two programs that crash the same way agree on nothing, with or without a shell in between.
#[test]
fn crashing_together_is_not_a_match() {
    let dir = project("together");
    let crash = "echo same; sh -c 'kill -SEGV $$'; exit $?";
    contract(&dir, crash, crash, "");
    let r = json(&dir);
    assert_eq!((&r["matched"], &r["failed"]), (&0.into(), &1.into()));
    assert_eq!(r["cases"][0]["problems"][0], "both programs crashed", "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}
