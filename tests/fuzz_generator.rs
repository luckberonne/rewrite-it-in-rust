//! `[diff.fuzz] generator`: inputs made by a program of the user.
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

/// The port breaks on a format that no mutation of the corpus is likely to make.
fn project(name: &str, generator: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-fuzz-gen-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "one\ntwo\n").unwrap();
    std::fs::write(dir.join("corpus/b.txt"), "three four\n").unwrap();
    std::fs::write(
        dir.join("new.sh"),
        "if grep -q zzzz \"$1\"; then echo wrong; else cat \"$1\"; fi\n",
    )
    .unwrap();
    let contract = format!(
        "[diff]\nold = \"cat\"\nnew = \"sh new.sh {{}}\"\ninputs = [\"corpus\"]\nruns = 1\ntimeout = 1\n[diff.fuzz]\ngenerator = {generator:?}\n"
    );
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    dir
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn the_generator_finds_what_mutations_do_not_and_the_report_counts_both() {
    let dir = project("ok", "printf 'zzzz %s\\n' \"$RIIR_SEED\"");
    let out = riir(&dir, &["diff", "--fuzz", "20", "--seed", "4", "--json"]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["fuzz"]["generator"]["inputs"], 10);
    assert_eq!(r["fuzz"]["generator"]["mutated"], 10);
    assert_eq!(r["fuzz"]["generated"], 20);
    // All ten of the generator's inputs fail, and only those: nothing else has `zzzz`.
    assert_eq!(r["fuzz"]["failed"], 10, "{}", r["fuzz"]);
    let again = riir(&dir, &["diff", "--fuzz", "20", "--seed", "4", "--json"]);
    let again: Value = serde_json::from_slice(&again.stdout).unwrap();
    let names = |r: &Value| r["cases"].to_string();
    assert_eq!(r["fuzz"]["seed"], again["fuzz"]["seed"]);
    assert_eq!(
        r["cases"].as_array().unwrap().len(),
        again["cases"].as_array().unwrap().len()
    );
    assert!(names(&r).contains("made by the generator"));
}

#[test]
fn a_generator_that_gives_less_than_it_should_stops_the_run() {
    for (name, command, why) in [
        ("exit", "echo broken >&2; exit 3", "exit 3: broken"),
        ("empty", "true", "printed nothing"),
        ("same", "echo same", "same input as an earlier one"),
        ("slow", "sleep 5", "took more than"),
        ("missing", "no-such-generator-program", "exit 127"),
    ] {
        let dir = project(name, command);
        let out = riir(&dir, &["diff", "--fuzz", "10", "--seed", "1"]);
        assert_eq!(out.status.code(), Some(2), "{name}: {}", stderr(&out));
        let text = stderr(&out);
        assert!(text.contains("RIIR_SEED="), "{name}: {text}");
        assert!(text.contains(why), "{name}: {text}");
        assert!(text.contains("generator"), "{name}: {text}");
        assert!(text.contains("--fuzz 10 --seed 1"), "{name}: {text}");
    }
}

#[test]
fn without_the_key_inputs_are_all_mutations() {
    let dir = project("none", "true");
    let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        toml.split("[diff.fuzz]").next().unwrap(),
    )
    .unwrap();
    let out = riir(&dir, &["diff", "--fuzz", "10", "--seed", "1", "--json"]);
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert!(r["fuzz"]["generator"].is_null());
    assert_eq!(r["fuzz"]["generated"], 10);
}

/// Thirty inputs in all: asked for a hundred, the generator has no more.
#[test]
fn a_generator_that_repeats_itself_runs_with_what_it_has_and_says_so() {
    let dir = project("few", "echo \"n$((RIIR_SEED % 30))\"");
    let args = ["diff", "--fuzz", "200", "--seed", "7", "--json"];
    let out = riir(&dir, &args);
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    let made = r["fuzz"]["generator"]["inputs"].as_u64().unwrap();
    assert!((10..=30).contains(&made), "{}", r["fuzz"]);
    assert_eq!(r["fuzz"]["generator"]["asked"], 100);
    assert_eq!(r["fuzz"]["generated"], 100 + made);
    // The same seed asks the same ones.
    let again: Value = serde_json::from_slice(&riir(&dir, &args).stdout).unwrap();
    let inputs = |r: &Value| {
        let cases = r["cases"].as_array().unwrap();
        let ids = cases.iter().map(|c| c["fuzz"]["input_id"].to_string());
        ids.collect::<Vec<_>>()
    };
    assert_eq!(inputs(&r), inputs(&again));
    let text = riir(&dir, &["diff", "--fuzz", "200", "--seed", "7"]);
    let text = String::from_utf8_lossy(&text.stdout);
    assert!(text.contains("asked for 100 and repeats itself"), "{text}");
    // A few repeats alone are replaced.
    let many = project("some", "echo \"n$((RIIR_SEED % 1000))\"");
    let out = riir(&many, &["diff", "--fuzz", "200", "--seed", "7", "--json"]);
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["fuzz"]["generator"]["inputs"], 100, "{}", r["fuzz"]);
    assert!(r["fuzz"]["generator"].get("asked").is_none());
}
