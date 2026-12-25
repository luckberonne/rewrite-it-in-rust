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
fn a_missing_script_means_the_help_could_not_be_run() {
    let dir = setup("broken", &contract("help = \"--help\"\n"));
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = \"./nothing-here {}\"\nnew = \"sh new.sh {}\"\nhelp = \"--help\"\n",
    )
    .unwrap();
    let out = riir(&dir, &["options"]);
    // the shell says 127 for a command it can't find: the help could not be run, and no help text was read.
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(text(&out).contains("help command failed"), "{}", text(&out));
}

/// A contract that keeps its tools in `tools/` and starts every run in a new directory.
fn fresh_project(name: &str, extra: &str) -> PathBuf {
    let contract = format!(
        "[diff]\nold = \"sh {{root}}/tools/old.sh\"\nnew = \"sh {{root}}/tools/new.sh\"\ncwd = \"fresh\"\nhelp = \"--help\"\n{extra}"
    );
    let dir = setup(name, &contract);
    std::fs::create_dir_all(dir.join("tools")).unwrap();
    for file in ["old.sh", "new.sh"] {
        std::fs::rename(dir.join(file), dir.join("tools").join(file)).unwrap();
    }
    dir
}

#[test]
fn a_fresh_contract_with_root_gets_its_help_run() {
    let dir = fresh_project("root", "\n[[diff.case]]\nname = \"a\"\nargs = \"-a\"\n");
    let out = riir(&dir, &["options", "--json"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let v: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(v["old"]["options"].as_array().unwrap().len(), 4, "{v}");
}

#[test]
fn options_run_in_steps_count_as_run() {
    let case =
        "\n[[diff.case]]\nname = \"s\"\nsteps = [\"\", \"-a x\", \"--output=f\", \"-n 3\"]\n";
    let dir = fresh_project("steps", case);
    let out = riir(&dir, &["options", "--json"]);
    let v: Value =
        serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&out)));
    assert_eq!(v["untested"], Value::Array(Vec::new()), "{v}");
    let out = riir(&dir, &["options", "--fail-on-untested-options"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
}

#[test]
fn a_help_command_that_can_not_run_says_so_and_exits_two() {
    let dir = fresh_project("gone", "");
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = \"{root}/tools/missing\"\nnew = \"{root}/tools/missing\"\ncwd = \"fresh\"\nhelp = \"--help\"\n",
    )
    .unwrap();
    let out = riir(&dir, &["options"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(text(&out).contains("help command failed"), "{}", text(&out));
    assert!(!text(&out).contains("no option found"), "{}", text(&out));
}

#[test]
fn config_names_the_contract_like_diff_does() {
    let dir = setup("config", &contract("help = \"--help\"\n"));
    std::fs::rename(dir.join("riir.toml"), dir.join("other.toml")).unwrap();
    let missing = riir(&dir, &["options"]);
    assert_ne!(missing.status.code(), Some(0), "{}", text(&missing));
    let out = riir(&dir, &["options", "--config", "other.toml"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    assert!(text(&out).contains("--output"), "{}", text(&out));
}

/// The cases are written before the port, and that is when the list of options is needed.
#[test]
fn works_before_the_port_exists() {
    let case = "help = \"--help\"\n[[diff.case]]\nname = \"all\"\nargs = \"-a\"\n";
    let dir = setup("no-port", &contract(case));
    std::fs::write(
        dir.join("riir.toml"),
        contract(case).replace("sh new.sh", "target/release/port"),
    )
    .unwrap();
    let out = riir(&dir, &["options"]);
    let shown = text(&out);
    assert_eq!(out.status.code(), Some(0), "{shown}");
    assert!(shown.contains("4 documented by the original\n"), "{shown}");
    assert!(shown.contains("the port was not read"), "{shown}");
    assert!(!shown.contains("not by the port"), "{shown}");
    // It still says which options have no case.
    let out = riir(&dir, &["options", "--fail-on-untested-options"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    // With all of them, a port that does not start is no pass for a build.
    let every = |name: &str| format!("[[diff.case]]\nname = \"{name}\"\nargs = \"{name}\"\n");
    let mut toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    for name in ["-n 3", "-o x"] {
        toml.push_str(&every(name));
    }
    std::fs::write(dir.join("riir.toml"), toml).unwrap();
    let out = riir(&dir, &["options"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out));
    let out = riir(&dir, &["options", "--fail-on-untested-options"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
}

#[test]
fn a_port_whose_help_fails_is_not_a_port_that_is_missing() {
    let dir = setup("bad-help", &contract("help = \"--help\"\n"));
    std::fs::write(dir.join("new.sh"), "sleep 30\n").unwrap();
    let toml = contract("help = \"--help\"\ntimeout = 1\n");
    std::fs::write(dir.join("riir.toml"), toml).unwrap();
    let out = riir(&dir, &["options"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
}

/// The place for an output is not an argument of the help: this program takes `--help` alone.
#[test]
fn the_places_for_outputs_are_not_asked_for_help() {
    let dir = setup(
        "places",
        "[diff]\nold = \"sh one.sh {} {out}/r.txt\"\nnew = \"sh one.sh {} {out}/r.txt\"\ninputs = [\"corpus\"]\nhelp = \"--help\"\n",
    );
    let script =
        "if [ \"$*\" = --help ]; then echo '  -q  quiet'; else echo '  -z  not asked alone'; fi\n";
    std::fs::write(dir.join("one.sh"), script).unwrap();
    let out = riir(&dir, &["options"]);
    let shown = text(&out);
    assert!(shown.contains("-q") && !shown.contains("-z"), "{shown}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_command_that_deletes_is_not_run_for_its_help() {
    let dir = setup(
        "deletes",
        "[diff]\nold = \"find {out} -delete\"\nnew = \"sh new.sh {}\"\ninputs = [\"corpus\"]\nhelp = \"-print\"\n",
    );
    let out = riir(&dir, &["options"]);
    let shown = text(&out);
    assert_eq!(out.status.code(), Some(2), "{shown}");
    assert!(shown.contains("not run"), "{shown}");
    assert!(dir.join("corpus/a.txt").is_file(), "{shown}");
}
