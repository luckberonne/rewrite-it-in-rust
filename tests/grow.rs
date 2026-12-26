//! End to end: `diff --grow` finds what only a long input shows.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn grow(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "diff", "--grow"])
        .args(args)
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

/// Both programs count the `_` of the input; `new` also runs `extra` (awk, with the count in `k`).
fn project(name: &str, extra: &str, rules: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-grow-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    let write = |file: &str, content: String| std::fs::write(dir.join(file), content).unwrap();
    write("corpus/a.txt", "a_b\n".into());
    let count = |extra: &str| {
        format!(
            "k=$(tr -dc _ < \"$1\" | wc -c)\nawk -v k=\"$k\" 'BEGIN {{ {extra}; print k + 0 }}'\n"
        )
    };
    write("old.sh", count("i = 0"));
    write("new.sh", count(extra));
    write(
        "riir.toml",
        format!(
            "[diff]\nold = 'sh old.sh {{}}'\nnew = 'sh new.sh {{}}'\ninputs = ['corpus']\n{rules}"
        ),
    );
    dir
}

#[test]
fn a_port_that_goes_quadratic_is_found() {
    // About a second at 512 KiB, and nothing at the size of the corpus.
    let dir = project(
        "quadratic",
        "for (i = 0; i < k * k / 10000; i++) s += i",
        "timeout = 60\n",
    );
    let (code, shown) = grow(&dir, &["600"]);
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("`_` repeated, 512 KiB"), "{shown}");
    assert!(
        shown.contains("times longer on an input 8 times longer"),
        "{shown}"
    );
    let kept = std::fs::read(dir.join(".riir/findings/grow-1.txt")).unwrap();
    assert_eq!(kept.len(), 512 * 1024);
    assert!(dir.join(".riir/findings/grow-1.txt.case.toml").is_file());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_answer_that_only_changes_on_a_long_input_is_found() {
    let dir = project("differs", "if (k > 60000) k = 60000", "");
    let (code, shown) = grow(&dir, &["600", "--json"]);
    assert_eq!(code, Some(1), "{shown}");
    let found: serde_json::Value = serde_json::from_str(&shown).unwrap();
    let first = &found["findings"][0];
    assert_eq!(first["kind"], "differs", "{shown}");
    assert!(found["findings"].as_array().unwrap().len() > 1, "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_same_program_shows_nothing_and_no_time_is_not_a_pass() {
    let dir = project(
        "same",
        "i = 0",
        "[[diff.case]]\nname = 'none'\nargs = 'x'\n",
    );
    let (code, shown) = grow(&dir, &["600"]);
    assert_eq!(code, Some(0), "{shown}");
    assert!(shown.contains("nothing in 9 kinds"), "{shown}");
    assert!(shown.contains("1 case(s) left out"), "{shown}");
    let (code, shown) = grow(&dir, &["0"]);
    assert_eq!(code, Some(3), "{shown}");
    assert!(shown.contains("8 kinds not tried"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_case_that_differs_as_it_is_comes_first() {
    let dir = project("already", "k = k + 1", "");
    let (code, shown) = grow(&dir, &[]);
    assert_eq!(code, Some(2), "{shown}");
    assert!(shown.contains("`corpus/a.txt` differs already"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn without_an_input_there_is_nothing_to_grow() {
    let dir = project("none", "i = 0", "[[diff.case]]\nname = 'x'\nargs = 'x'\n");
    let (code, shown) = grow(&dir, &["--case", "x"]);
    assert_eq!(code, Some(2), "{shown}");
    assert!(shown.contains("no case has any"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}
