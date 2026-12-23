//! `cargo riir options`: what each program documents, and which options nothing runs.
#![cfg(unix)]

use serde_json::Value;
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

const HELP: &str = "Usage: tool [OPTION]...\n  -a, --all         everything\n  -n, --lines=N     count lines\n  -o, --output=FILE  write the result to FILE\n  -h, --help        help\n";

/// The port documents everything except `--output`, and one more.
const NEW_HELP: &str = "Usage: tool [OPTION]...\n  -a, --all         everything\n  -n, --lines=N     count lines\n  -z, --zeta        new\n  -h, --help        help\n";

fn setup(name: &str, contract: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-options-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "x\n").unwrap();
    for (file, help) in [("old.sh", HELP), ("new.sh", NEW_HELP)] {
        let script =
            format!("case \"$1\" in --help) cat <<'EOF'\n{help}EOF\n;; *) cat \"$1\" ;; esac\n");
        std::fs::write(dir.join(file), script).unwrap();
    }
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    dir
}

fn contract(extra: &str) -> String {
    format!(
        "[diff]\nold = \"sh old.sh {{}}\"\nnew = \"sh new.sh {{}}\"\ninputs = [\"corpus\"]\n{extra}"
    )
}

#[test]
fn reports_missing_and_untested_options() {
    let dir = setup(
        "report",
        &contract("help = \"--help\"\n[[diff.case]]\nname = \"all\"\nargs = \"-a\"\n"),
    );
    let out = riir(&dir, &["options"]);
    let shown = text(&out);
    assert_eq!(
        out.status.code(),
        Some(0),
        "a report is not a gate: {shown}"
    );
    assert!(
        shown.contains("4 documented by the original, 4 by the port"),
        "{shown}"
    );
    assert!(shown.contains("not by the port"), "{shown}");
    assert!(shown.contains("--output"), "{shown}");
    assert!(
        shown.contains("-z --zeta") || shown.contains("--zeta -z"),
        "{shown}"
    );
    assert!(
        shown.contains("2 option(s) of the original that no case"),
        "{shown}"
    );
    assert!(shown.contains(r#"["--lines", "{number}"],"#), "{shown}");
    assert!(
        shown.contains(r#"["--output", "{word}"],  # may write or delete"#),
        "{shown}"
    );
    assert!(shown.contains("warning"), "{shown}");
}

#[test]
fn json_has_the_same_facts() {
    let dir = setup("json", &contract("help = \"--help\"\n"));
    let out = riir(&dir, &["options", "--json"]);
    let v: Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&out)));
    assert_eq!(v["old"]["options"].as_array().unwrap().len(), 4);
    assert_eq!(v["missing_in_port"], serde_json::json!(["--output", "-o"]));
    assert_eq!(v["untested"].as_array().unwrap().len(), 3);
}

#[test]
fn fails_only_when_asked() {
    let dir = setup("gate", &contract("help = \"--help\"\n"));
    let out = riir(&dir, &["options", "--fail-on-untested-options"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    // Fuzz entries and cases cover them all.
    let all = "help = \"--help\"\n[diff.fuzz]\nargs = [[\"-a\"], [\"--lines\", \"{number}\"], [\"--output\", \"{word}\"]]\n";
    let dir = setup("covered", &contract(all));
    let out = riir(&dir, &["options", "--fail-on-untested-options"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(
        text(&out).contains("run only with `--fuzz`"),
        "{}",
        text(&out)
    );
}

#[test]
fn a_help_with_no_option_says_so_and_fails_the_gate() {
    let dir = setup("none", &contract("help = \"--version\"\n"));
    std::fs::write(dir.join("old.sh"), "echo 'tool 1.0'\n").unwrap();
    let out = riir(&dir, &["options"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(
        text(&out).contains("no option found: the help of the original has no line"),
        "{}",
        text(&out)
    );
    let out = riir(&dir, &["options", "--fail-on-untested-options"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
}

#[test]
fn one_option_per_program_and_no_help_key() {
    let both = "help = { old = \"--help\", new = \"--help\" }\n";
    let dir = setup("each", &contract(both));
    assert_eq!(riir(&dir, &["options"]).status.code(), Some(0));
    let dir = setup("missing", &contract(""));
    let out = riir(&dir, &["options"]);
    assert_ne!(out.status.code(), Some(0));
    assert!(text(&out).contains("no `help` in [diff]"), "{}", text(&out));
}

#[test]
fn a_missing_script_has_no_options() {
    let dir = setup("broken", &contract("help = \"--help\"\n"));
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = \"sh nothing.sh {}\"\nnew = \"sh new.sh {}\"\nhelp = \"--help\"\n",
    )
    .unwrap();
    let out = riir(&dir, &["options"]);
    // `sh` starts and prints that the script is missing: that is its help text. Nothing is read.
    assert!(text(&out).contains("no option found"), "{}", text(&out));
}
