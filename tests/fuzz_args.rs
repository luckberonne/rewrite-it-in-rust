//! `[diff.fuzz] args`: options combined on top of the mutated inputs.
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

fn json(out: &Output) -> Value {
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| {
        panic!(
            "{e}: {}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        )
    })
}

/// A port that differs from the original in two options: `--max 0` and `--name` with an
/// apostrophe in it. Everything else, input included, is the same.
const OLD: &str = r#"
f=$1; shift; max=; name=
while [ $# -gt 0 ]; do
  case "$1" in
    -u) up=1 ;;
    -n) num=1 ;;
    --max) shift; max=$1 ;;
    --name) shift; name=$1 ;;
    *) echo "unknown $1" >&2; exit 2 ;;
  esac
  shift
done
[ -n "$name" ] && printf '%s\n' "name:$name"
if [ -n "$max" ]; then head -n "$max" "$f"; else cat "$f"; fi
"#;

fn project(name: &str, keys: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-fuzz-args-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "one\ntwo\nthree\n").unwrap();
    std::fs::write(dir.join("corpus/b.txt"), "four five\n").unwrap();
    std::fs::write(dir.join("old.sh"), OLD).unwrap();
    // `--max 0` means no limit; a name with an apostrophe is cut there.
    let new = OLD
        .replace(
            r#"head -n "$max" "$f""#,
            r#"if [ "$max" = 0 ]; then cat "$f"; else head -n "$max" "$f"; fi"#,
        )
        .replace(r#""name:$name""#, r#""name:${name%%\'*}""#);
    std::fs::write(dir.join("new.sh"), new).unwrap();
    let contract = format!(
        "[diff]\nold = \"sh old.sh {{}}\"\nnew = \"sh new.sh {{}}\"\ninputs = [\"corpus\"]\nruns = 1\n{keys}"
    );
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    dir
}

const KEYS: &str = r#"
[diff.fuzz]
args = [["-u"], ["-n"], ["--max", "{number}"], ["--name", "{word}"]]
"#;

fn failing(report: &Value) -> Vec<&Value> {
    report["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["ok"] == false && c["fuzz"].is_object())
        .collect()
}

#[test]
fn without_the_keys_nothing_changes() {
    let plain = project("plain", "");
    let keyed = project("keyed", KEYS);
    let run = |dir: &Path| {
        json(&riir(
            dir,
            &["diff", "--fuzz", "40", "--seed", "5", "--json"],
        ))
    };
    let (plain, keyed) = (run(&plain), run(&keyed));
    assert_eq!(plain["failed"], 0, "{}", plain["fuzz"]);
    assert!(plain["fuzz"]["args"].is_null());
    assert!(plain["cases"][3]["fuzz"]["args"].is_null());
    let inputs = |r: &Value| -> Vec<String> {
        r["cases"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|c| c["fuzz"].as_object())
            .map(|z| format!("{} {:?}", z["from"], z["mutations"]))
            .collect()
    };
    assert_eq!(inputs(&plain), inputs(&keyed), "the mutated inputs");
}

#[test]
fn options_find_what_files_cannot_and_shrink_to_the_few_that_matter() {
    let dir = project("find", KEYS);
    let out = riir(&dir, &["diff", "--fuzz", "150", "--seed", "11", "--json"]);
    assert_eq!(out.status.code(), Some(1));
    let report = json(&out);
    let args = &report["fuzz"]["args"];
    assert_eq!(args["options"], 4);
    assert!(args["invalid"].as_u64().unwrap() > 0, "{args}");
    let failures = failing(&report);
    assert!(!failures.is_empty());

    let shrunk: Vec<&str> = failures
        .iter()
        .filter_map(|c| c["fuzz"]["shrunk"]["args"].as_str())
        .collect();
    assert!(
        shrunk.contains(&"--max 0"),
        "--max 0 alone is enough: {shrunk:?}"
    );
    assert!(
        shrunk.contains(&"--name 'it'\\''s'"),
        "the apostrophe survives the shell: {shrunk:?}"
    );
    assert!(
        shrunk
            .iter()
            .all(|a| !a.contains("-u") && !a.contains("-n ")),
        "{shrunk:?}"
    );

    // The finding replays: the saved case, pasted into a contract, fails the same way.
    let saved = failures
        .iter()
        .find(|c| c["fuzz"]["shrunk"]["args"] == "--max 0")
        .and_then(|c| c["fuzz"]["saved"].as_str())
        .unwrap();
    let case = std::fs::read_to_string(dir.join(format!("{saved}.case.toml"))).unwrap();
    assert!(case.contains("args = \"--max 0\""), "{case}");
    let replay = project("replay", "");
    std::fs::create_dir_all(replay.join(".riir/findings")).unwrap();
    std::fs::copy(dir.join(saved), replay.join(saved)).unwrap();
    let contract = std::fs::read_to_string(replay.join("riir.toml")).unwrap();
    std::fs::write(
        replay.join("riir.toml"),
        format!(
            "{}\n{case}",
            contract.replace("inputs = [\"corpus\"]\n", "")
        ),
    )
    .unwrap();
    let out = riir(&replay, &["diff", "--json"]);
    assert_eq!(
        out.status.code(),
        Some(1),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert_eq!(json(&out)["failed"], 1);
}

#[test]
fn the_same_seed_makes_the_same_arguments() {
    let dir = project("seed", KEYS);
    let run = || {
        let r = json(&riir(
            &dir,
            &["diff", "--fuzz", "60", "--seed", "3", "--json"],
        ));
        r["cases"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|c| c["fuzz"]["args"].as_str().map(str::to_string))
            .collect::<Vec<_>>()
    };
    let first = run();
    assert!(first.len() > 30);
    assert_eq!(first, run());
}

#[test]
fn a_case_with_its_own_arguments_shows_them_in_its_findings() {
    let dir = project("own", "");
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = \"sh old.sh {}\"\nnew = \"sh new.sh {}\"\nruns = 1\n\n[[diff.case]]\nname = \"zero\"\ninput = \"corpus/a.txt\"\nargs = \"--max 0\"\n",
    )
    .unwrap();
    // The corpus case itself fails; mutants of it fail with the same arguments.
    let out = riir(&dir, &["diff", "--fuzz", "8", "--seed", "2", "--json"]);
    let report = json(&out);
    let failures = failing(&report);
    assert!(!failures.is_empty(), "{report}");
    let saved = failures[0]["fuzz"]["saved"].as_str().unwrap();
    assert_eq!(failures[0]["fuzz"]["args"], "--max 0");
    let case = std::fs::read_to_string(dir.join(format!("{saved}.case.toml"))).unwrap();
    assert!(case.contains("args = \"--max 0\""), "{case}");
}
