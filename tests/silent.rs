//! End-to-end: matches with nothing behind them but an exit code.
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

/// `in/1` to `in/<files>`, `old.sh` and `new.sh`.
fn project(name: &str, files: usize, old: &str, new: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-silent-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    for i in 1..=files {
        std::fs::write(dir.join(format!("in/{i}")), format!("{i}\n")).unwrap();
    }
    std::fs::write(dir.join("old.sh"), old).unwrap();
    std::fs::write(dir.join("new.sh"), new).unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = 'sh old.sh {}'\nnew = 'sh new.sh {}'\ninputs = ['in']\nruns = 1\n",
    )
    .unwrap();
    dir
}

const MOSTLY: &str = "most matches compare only the exit code";

#[test]
fn failing_the_same_way_is_counted_apart() {
    let dir = project(
        "todo",
        40,
        "[ $1 = in/1 ] && { echo one; exit 0; }\necho 'usage: tool FILE' >&2; exit 2\n",
        "[ $1 = in/1 ] && { echo one; exit 0; }\n\
         printf 'panicked at src/main.rs:2:5:\\nnot yet implemented\\n' >&2\n\
         echo 'note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace' >&2\n\
         exit 2\n",
    );
    let counted = "39 of 40 matches compare only the exit code: both programs fail without output";
    let xml = dir.join("r.xml");
    let out = riir(&dir, &["--junit", xml.to_str().unwrap()]);
    let shown = stdout(&out);
    // A note, not a failure: a missing file is a fine case.
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(shown.contains(counted), "{shown}");
    assert!(
        shown.contains("exit 2, old: usage: tool FILE, new: not yet implemented"),
        "{shown}"
    );
    assert!(shown.contains(MOSTLY), "{shown}");
    assert!(!shown.contains("Parity holds"), "{shown}");

    let junit = std::fs::read_to_string(&xml).unwrap();
    assert!(junit.contains(counted), "{junit}");
    assert_eq!(junit.matches("only the exit code was compared").count(), 39);
    let md = stdout(&riir(&dir, &["--markdown"]));
    assert!(md.starts_with("### ⚠️"), "{md}");
    assert!(md.contains(counted) && md.contains(MOSTLY), "{md}");

    let r: Value = serde_json::from_slice(&riir(&dir, &["--json"]).stdout).unwrap();
    assert_eq!(r["exit_code_only"]["matches"], 39);
    assert_eq!(r["exit_code_only"]["both_fail"], 39);
    let cases = r["cases"].as_array().unwrap();
    let marked = cases.iter().filter(|c| c["only_exit_code"] == true).count();
    assert_eq!(marked, 39);
    let _ = std::fs::remove_dir_all(&dir);
}

/// A few of them next to real matches get the note and keep the verdict.
#[test]
fn a_few_quiet_cases_are_fine() {
    let script = "case $1 in in/1) exit 3 ;; in/2) exit 0 ;; *) cat $1 ;; esac\n";
    let dir = project("few", 6, script, script);
    let shown = stdout(&riir(&dir, &[]));
    assert!(
        shown.contains(
            "2 of 6 matches compare only the exit code: neither program prints anything (both fail in 1)"
        ),
        "{shown}"
    );
    assert!(shown.contains("Parity holds"), "{shown}");
    // With stderr in the contract, an error message is something to compare.
    let script = "[ $1 = in/6 ] && { echo six; exit 0; }\necho bad input >&2; exit 1\n";
    std::fs::write(dir.join("old.sh"), script).unwrap();
    std::fs::write(dir.join("new.sh"), script).unwrap();
    assert!(stdout(&riir(&dir, &[])).contains(MOSTLY));
    let shown = stdout(&riir(&dir, &["--compare-stderr"]));
    assert!(!shown.contains("only the exit code"), "{shown}");
    assert!(shown.contains("Parity holds"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Programs that succeed and print nothing have the same problem.
#[test]
fn quiet_successes_count_too() {
    let script = "[ $1 = in/1 ] && echo one\nexit 0\n";
    let dir = project("quiet", 10, script, script);
    let shown = stdout(&riir(&dir, &[]));
    assert!(
        shown.contains(
            "9 of 10 matches compare only the exit code: both programs succeed without output"
        ),
        "{shown}"
    );
    assert!(shown.contains(MOSTLY), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn generated_inputs_that_both_reject_are_counted_apart() {
    // Only takes a file that is a number.
    let script =
        "grep -qx '[0-9][0-9]*' $1 && [ $(wc -l < $1) = 1 ] || { echo no >&2; exit 1; }\ncat $1\n";
    let dir = project("fuzz", 3, script, script);
    let args = ["--fuzz", "60", "--seed", "1"];
    let r: Value =
        serde_json::from_slice(&riir(&dir, &[&args[..], &["--json"]].concat()).stdout).unwrap();
    let fuzz = &r["fuzz"];
    let quiet = fuzz["only_exit_code"].as_u64().unwrap();
    assert!(quiet > 30 && quiet < 60, "{fuzz}");
    assert_eq!(r["exit_code_only"]["matches"], quiet, "{fuzz}");
    let shown = stdout(&riir(&dir, &args));
    let counted = format!("{quiet} of 60 matches: both programs reject the input without output");
    assert!(shown.contains(&counted), "{shown}");
    assert!(shown.contains(MOSTLY), "{shown}");
    let md = stdout(&riir(&dir, &[&args[..], &["--markdown"]].concat()));
    assert!(md.contains(&counted), "{md}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The way the report recommends to compare written files must catch a port that writes nothing.
#[test]
fn the_recipe_for_written_files_works() {
    let dir = project("recipe", 4, "", "");
    let with = |old: &str, new: &str| {
        let out = riir(&dir, &["--old", old, "--new", new, "--inputs", "in"]);
        (out.status.code(), stdout(&out))
    };
    let (_, shown) = with("cp {} out.json", "true {} out.json");
    let recipe = shown
        .split('`')
        .find(|part| part.contains("tool {}"))
        .unwrap_or_else(|| panic!("no recipe: {shown}"));
    for text in ["docs/in-depth.md", "skills/rust-parity-testing/SKILL.md"] {
        let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(text);
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.contains(recipe), "{recipe} is not what the docs say");
    }
    let port = |tool: &str| recipe.replace("tool", tool);
    let (code, shown) = with(&port("cp"), &port("true"));
    assert_eq!(code, Some(1), "{shown}");
    assert_eq!(with(&port("cp"), &port("cp")).0, Some(0));
    let _ = std::fs::remove_dir_all(&dir);
}
