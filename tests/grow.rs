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
    let kept = shown
        .lines()
        .find_map(|l| l.trim().strip_prefix("kept at "));
    let kept = dir.join(kept.expect(&shown));
    assert_eq!(std::fs::read(&kept).unwrap().len(), 512 * 1024);
    assert!(PathBuf::from(format!("{}.case.toml", kept.display())).is_file());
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
    assert!(shown.contains("nothing found in 9 kinds"), "{shown}");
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
    assert!(
        shown.contains("`corpus/a.txt` does not match as it is"),
        "{shown}"
    );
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

/// The project with other programs: `$1` is the input.
fn scripts(name: &str, old: &str, new: &str, rules: &str) -> PathBuf {
    let dir = project(name, "i = 0", rules);
    std::fs::write(dir.join("old.sh"), old).unwrap();
    std::fs::write(dir.join("new.sh"), new).unwrap();
    dir
}

#[test]
fn what_fails_once_is_not_forgotten() {
    let dir = scripts(
        "once",
        "wc -c < \"$1\"\n",
        "n=$(wc -c < \"$1\")\nif [ $n -gt 1000 ] && [ ! -e seen ]; then touch seen; kill -SEGV $$; fi\nwc -c < \"$1\"\n",
        "",
    );
    let (code, shown) = grow(&dir, &["600"]);
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("differed in one of two runs"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_port_that_hangs_is_found_beside_a_slow_original() {
    let slow =
        |then: &str| format!("if [ $(wc -c < \"$1\") -gt 1000 ]; then {then}; fi\necho ok\n");
    let dir = scripts(
        "hang",
        &slow("sleep 1.2"),
        &slow("sleep 1000"),
        "timeout = 2\n",
    );
    let (code, shown) = grow(&dir, &["1"]);
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("goes over the time limit"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_the_original_cannot_finish_is_not_a_pass() {
    let dir = scripts(
        "slow-original",
        "if [ $(wc -c < \"$1\") -gt 1000 ]; then sleep 1000; fi\necho ok\n",
        "if [ $(wc -c < \"$1\") -gt 1000 ]; then echo wrong; exit 7; fi\necho ok\n",
        "timeout = 0.5\n",
    );
    let (code, shown) = grow(&dir, &["1"]);
    assert_eq!(code, Some(3), "{shown}");
    assert!(shown.contains("not compared up to the longest"), "{shown}");
    assert!(!shown.contains('✓'), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn two_programs_that_say_nothing_are_not_compared() {
    let dir = scripts("silent", "exit 2\n", "exit 2\n", "");
    let (code, shown) = grow(&dir, &["600"]);
    assert_eq!(code, Some(3), "{shown}");
    assert!(shown.contains("in 9 both programs fail without"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn signs_reach_every_case_and_stdin_grows_too() {
    // Wrong only with `-x`, on a sign that only the other case's input has.
    let count = "k=$(tr -dc _ < \"$1\" | wc -c)\n";
    let dir = scripts(
        "cross",
        &format!("{count}echo $((k))\n"),
        &format!("{count}[ \"$2\" = -x ] && [ $k -gt 5000 ] && k=0\necho $((k))\n"),
        "[[diff.case]]\nname = 'x'\ninput = 'b.txt'\nargs = '-x'\n",
    );
    std::fs::write(dir.join("b.txt"), "b\n").unwrap();
    let (code, shown) = grow(&dir, &["600"]);
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("arguments `-x`"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);

    let count = "k=$(wc -c)\n";
    let dir = scripts(
        "both",
        &format!("{count}echo $((k))\n"),
        &format!("{count}[ $k -gt 5000 ] && k=0\necho $((k))\n"),
        "[[diff.case]]\nname = 'x'\ninput = 'corpus/a.txt'\nstdin = 'b.in'\n",
    );
    std::fs::write(dir.join("b.in"), "b\n").unwrap();
    let (code, shown) = grow(&dir, &["600", "--case", "x"]);
    assert_eq!(code, Some(1), "{shown}");
    let kept = shown
        .lines()
        .find_map(|l| l.trim().strip_prefix("kept at "));
    let case = std::fs::read_to_string(dir.join(format!("{}.case.toml", kept.expect(&shown))));
    let case = case.unwrap();
    assert!(case.contains("input = \"corpus/a.txt\""), "{case}");
    assert!(case.contains("stdin = \".riir/findings/grow-"), "{case}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_failure_of_the_shorter_input_run_again_counts() {
    // Slower by a constant, so the shorter input runs again, and the port dies on it then.
    let dir = scripts(
        "drop",
        "wc -c < \"$1\"\n",
        "n=$(($(wc -c < \"$1\")))\n[ $n -gt 60000 ] && sleep 0.3\nif [ $n = 8192 ]; then echo x >> \"$0.runs\"; [ $(($(wc -l < \"$0.runs\") % 2)) = 0 ] && kill -SEGV $$; fi\nwc -c < \"$1\"\n",
        "",
    );
    let (code, shown) = grow(&dir, &["600"]);
    assert_eq!(code, Some(1), "{shown}");
    assert!(shown.contains("differed in one of two runs"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_kept_case_fails_again_and_two_cases_are_two_files() {
    // Wrong with the fixture, on a long stdin.
    let read = "k=$(($(wc -c)))\n";
    let dir = scripts(
        "replay",
        &format!("{read}echo $k\n"),
        &format!("{read}[ -e mark ] && [ $k -gt 5000 ] && k=0\necho $k\n"),
        "cwd = 'fresh'\n[[diff.case]]\nname = 'x'\ninput = 'x.cfg'\nstdin = 'b.in'\nfixture = 'fx'\n[[diff.case]]\nname = 'y'\ninput = 'y.cfg'\nstdin = 'b.in'\nfixture = 'fx'\n",
    );
    std::fs::create_dir(dir.join("fx")).unwrap();
    for file in ["b.in", "x.cfg", "y.cfg", "fx/mark"] {
        std::fs::write(dir.join(file), "b\n").unwrap();
    }
    let contract = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    let contract = contract.replace("sh old.sh", "sh {root}/old.sh");
    let contract = contract.replace("sh new.sh", "sh {root}/new.sh");
    std::fs::write(dir.join("riir.toml"), &contract).unwrap();
    let (code, shown) = grow(&dir, &["600", "--case", "x", "--case", "y", "--show", "99"]);
    assert_eq!(code, Some(1), "{shown}");
    let kept: Vec<&str> = shown
        .lines()
        .filter_map(|l| l.trim().strip_prefix("kept at "))
        .collect();
    let different: std::collections::HashSet<_> = kept.iter().collect();
    assert_eq!(kept.len(), different.len(), "{shown}");
    let case = std::fs::read_to_string(dir.join(format!("{}.case.toml", kept[0]))).unwrap();
    std::fs::write(dir.join("riir.toml"), format!("{contract}\n{case}")).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "diff", "--case", "grow:*"])
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1), "{case}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_input_and_a_stdin_that_fail_are_two_files() {
    let program =
        |wrong: &str| format!("a=$(($(wc -c)))\nb=$(($(wc -c < \"$1\")))\n{wrong}\necho $a $b\n");
    let dir = scripts(
        "roles",
        &program(""),
        &program("[ $a -gt 5000 ] && a=0\n[ $b -gt 5000 ] && b=0"),
        "[[diff.case]]\nname = 'x'\ninput = 'corpus/a.txt'\nstdin = 'b.txt'\n",
    );
    std::fs::write(dir.join("b.txt"), "a_b\n").unwrap();
    let (code, shown) = grow(&dir, &["600", "--case", "x", "--show", "99"]);
    assert_eq!(code, Some(1), "{shown}");
    let kept: Vec<&str> = shown
        .lines()
        .filter_map(|l| l.trim().strip_prefix("kept at "))
        .collect();
    let different: std::collections::HashSet<_> = kept.iter().collect();
    assert_eq!(kept.len(), 10, "{shown}");
    assert_eq!(different.len(), 10, "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}
