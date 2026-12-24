//! End-to-end: the environment the programs of a contract run in.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn project(name: &str, contract: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-env-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    dir
}

/// Run the contract on a machine that sets `machine`. `None` removes the variable.
fn diff(dir: &Path, machine: &[(&str, Option<&str>)]) -> serde_json::Value {
    let mut riir = Command::new(env!("CARGO_BIN_EXE_cargo-riir"));
    riir.args(["diff", "--json"]).current_dir(dir);
    for (name, value) in machine {
        match value {
            Some(value) => riir.env(name, value),
            None => riir.env_remove(name),
        };
    }
    let out = riir.output().unwrap();
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
}

/// Three hours behind UTC, a UTF-8 locale and a wide terminal. POSIX zone names need no zone files.
const LAPTOP: &[(&str, Option<&str>)] = &[
    ("TZ", Some("ART3")),
    ("LANG", Some("es_AR.UTF-8")),
    ("LC_ALL", Some("es_AR.UTF-8")),
    ("COLUMNS", Some("213")),
    ("TERM", Some("xterm-256color")),
    ("FORCE_COLOR", Some("1")),
];

const CI: &[(&str, Option<&str>)] = &[
    ("TZ", None),
    ("LANG", Some("C.UTF-8")),
    ("LC_ALL", None),
    ("COLUMNS", None),
    ("TERM", None),
    ("CI", Some("true")),
];

/// The old program prints what it finds, the new one what the contract promises.
#[test]
fn a_clean_environment_is_the_same_on_every_machine() {
    let contract = |clean: &str| {
        format!(
            r#"
[diff]
old = 'date +%Z; echo "$TZ|$LANG|$LC_ALL|$COLUMNS|$TERM|$FORCE_COLOR$CI"; test -n "$PATH" && test -n "$HOME" && echo found'
new = 'echo UTC; echo "UTC|C||80|dumb|"; echo found'
runs = 1
{clean}
[[diff.case]]
name = "environment"
"#
        )
    };
    let dir = project("clean", &contract("clean_env = true"));
    for machine in [LAPTOP, CI] {
        let r = diff(&dir, machine);
        assert_eq!(r["matched"], 1, "{r}");
    }
    // Without it, the machine decides.
    std::fs::write(dir.join("riir.toml"), contract("")).unwrap();
    let r = diff(&dir, LAPTOP);
    assert_eq!(r["cases"][0]["first_diff"]["old"], "ART", "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The machine, then `clean_env`, then `[diff.env]`, then the case: the closest one wins.
#[test]
fn a_case_overrides_the_contract_and_the_contract_the_machine() {
    let contract = |clean: bool| {
        format!(
            r#"
[diff]
old = 'echo "$TZ $LANG $COLUMNS $GREETING"; echo'
new = "echo"
clean_env = {clean}
runs = 1

[diff.env]
TZ = "JST-9"
COLUMNS = "100"
GREETING = "hola"

[[diff.case]]
name = "contract"

[[diff.case]]
name = "case"
env = {{ LANG = "de_DE.UTF-8", GREETING = "" }}
"#
        )
    };
    let dir = project("order", &contract(true));
    let printed = |r: &serde_json::Value, i: usize| r["cases"][i]["first_diff"]["old"].clone();
    let r = diff(&dir, LAPTOP);
    assert_eq!(printed(&r, 0), "JST-9 C 100 hola", "{r}");
    assert_eq!(printed(&r, 1), r"JST-9 de_DE.UTF-8 100\x20", "{r}");

    // `[diff.env]` works on its own: the rest comes from the machine.
    std::fs::write(dir.join("riir.toml"), contract(false)).unwrap();
    let r = diff(&dir, LAPTOP);
    assert_eq!(printed(&r, 0), "JST-9 es_AR.UTF-8 100 hola", "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// The input travels in a variable too. If the contract could change it, every case would run on
/// the same file and the report would name another.
#[test]
fn the_environment_cannot_change_the_input() {
    let dir = project(
        "input",
        r#"
[diff]
old = "cat {}"
new = "echo two"
inputs = ["b.txt"]
runs = 1

[diff.env]
RIIR_INPUT = "a.txt"

[[diff.case]]
name = "case"
input = "b.txt"
env = { RIIR_INPUT = "a.txt" }
"#,
    );
    std::fs::write(dir.join("a.txt"), "one\n").unwrap();
    std::fs::write(dir.join("b.txt"), "two\n").unwrap();
    let r = diff(&dir, CI);
    assert_eq!(r["matched"], 2, "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn values_must_be_text() {
    let dir = project(
        "types",
        "[diff]\nold = 'echo'\nnew = 'echo'\n[diff.env]\nCOLUMNS = 80\n[[diff.case]]\nname = 'x'\n",
    );
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("diff")
        .current_dir(&dir)
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    let shown = String::from_utf8_lossy(&out.stderr);
    assert!(
        shown.contains("COLUMNS") && shown.contains("string"),
        "{shown}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// An empty variable is not a missing one, and programs tell them apart.
#[test]
fn a_case_can_run_without_a_variable() {
    let show = "echo \"${HOME-none}|${MODE-none}|${LEFT-none}\"";
    let contract = |unset: &str, new: &str| {
        format!(
            "[diff]\nold = '{show}'\nnew = '{new}'\nenv = {{ MODE = 'fast' }}\n[[diff.case]]\nname = 'bare'\nunset = [{unset}]\n"
        )
    };
    let dir = project(
        "unset",
        &contract("'HOME', 'MODE', 'LEFT'", "echo \"none|none|none\""),
    );
    let machine = [("HOME", Some("/home/x")), ("LEFT", Some(""))];
    let v = diff(&dir, &machine);
    assert_eq!((&v["matched"], &v["failed"]), (&1.into(), &0.into()), "{v}");
    std::fs::write(
        dir.join("riir.toml"),
        contract("", "echo \"/home/x|fast|\""),
    )
    .unwrap();
    let v = diff(&dir, &machine);
    assert_eq!((&v["matched"], &v["failed"]), (&1.into(), &0.into()), "{v}");
    // What prepares the case runs without it too, and so does the case that replays a finding.
    std::fs::write(dir.join("in.txt"), "one\ntwo\n").unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\ncwd = 'fresh'\nold = 'cat'\nnew = 'cat; echo x'\nenv = { MODE = 'fast' }\n[[diff.case]]\nname = 'bare'\nstdin = 'in.txt'\nbefore = 'test -z \"${MODE+set}\"'\nunset = ['MODE']\n",
    )
    .unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["diff", "--fuzz", "2", "--seed", "1"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(!said.contains("the preparation failed"), "{said}");
    let replay = std::fs::read_dir(dir.join(".riir/findings"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .find(|p| p.to_string_lossy().ends_with(".case.toml"))
        .expect("the case is next to the finding");
    let replay = std::fs::read_to_string(replay).unwrap();
    assert!(replay.contains("unset = [\"MODE\"]"), "{replay}");
    let refused = |case: &str, why: &str| {
        let toml =
            format!("[diff]\nold = 'true'\nnew = 'true'\n[[diff.case]]\nname = 'x'\n{case}\n");
        std::fs::write(dir.join("riir.toml"), toml).unwrap();
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .arg("diff")
            .current_dir(&dir)
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{said}");
        assert!(said.contains(why), "{said}");
    };
    refused("env = { A = '1' }\nunset = ['A']", "both sets and unsets A");
    refused("unset = ['A=1']", "not the name of a variable");
    let _ = std::fs::remove_dir_all(&dir);
}
