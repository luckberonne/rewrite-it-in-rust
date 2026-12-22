//! End-to-end: how long a program may take, and which cases got slower.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::time::{Duration, Instant};

fn project(name: &str, contract: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-limits-{name}-{}", std::process::id()));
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

#[test]
fn a_slow_case_can_have_its_own_timeout() {
    let dir = project(
        "case",
        r#"
[diff]
old = "echo"
new = "echo"
timeout = 0.5
runs = 1

[[diff.case]]
name = "the whole archive"
args = "x; sleep 1"
timeout = 20

[[diff.case]]
name = "hangs"
args = "x; sleep 1"
"#,
    );
    let r = json(&dir, &[]);
    assert_eq!(r["cases"][0]["ok"], true, "{r}");
    assert_eq!(
        r["cases"][1]["problems"][0], "old timed out after 0.5s",
        "{r}"
    );
    // --timeout is for the cases that say nothing.
    let r = json(&dir, &["--timeout", "0.4"]);
    assert_eq!((&r["matched"], &r["failed"]), (&1.into(), &1.into()), "{r}");

    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = 'echo'\nnew = 'echo'\n[[diff.case]]\nname = 'big'\ntimeout = 0\n",
    )
    .unwrap();
    let out = riir(&dir, &[]);
    assert_eq!(out.status.code(), Some(2));
    let shown = String::from_utf8_lossy(&out.stderr);
    assert!(
        shown.contains("`big`") && shown.contains("timeout"),
        "{shown}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn the_port_can_be_held_to_the_original_s_time() {
    let contract = |factor: &str| {
        format!(
            r#"
[diff]
old = "echo"
new = "echo"
timeout = 30
timeout_factor = {factor}
runs = 2

[[diff.case]]
name = "fine"
args = "x"

[[diff.case]]
name = "hangs"
args = 'x; test "$SIDE" = old || sleep 30'
"#
        )
        .replace("old = \"echo\"", "old = \"SIDE=old; echo\"")
    };
    let dir = project("factor", &contract("5"));
    let start = Instant::now();
    let r = json(&dir, &[]);
    // Without the factor this takes 30 seconds.
    assert!(start.elapsed() < Duration::from_secs(15), "{r}");
    assert_eq!(r["cases"][0]["ok"], true, "{r}");
    assert_eq!(
        r["cases"][1]["problems"][0], "new timed out after 2.0s (timeout_factor 5)",
        "{r}"
    );
    for factor in ["0.5", "nan", "inf", "-1"] {
        std::fs::write(dir.join("riir.toml"), contract(factor)).unwrap();
        let out = riir(&dir, &[]);
        let shown = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(2), "{factor}: {shown}");
        assert!(shown.contains("timeout_factor"), "{shown}");
    }
    // Past any clock: the timeout is the limit.
    std::fs::write(dir.join("riir.toml"), contract("1e300")).unwrap();
    let r = json(&dir, &["--timeout", "0.5"]);
    assert_eq!(
        r["cases"][1]["problems"][0], "new timed out after 0.5s",
        "{r}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_faster_total_does_not_hide_a_slower_case() {
    let dir = project(
        "slower",
        r#"
[diff]
old = "SIDE=old; echo"
new = "SIDE=new; echo"
runs = 2

[[diff.case]]
name = "startup"
args = 'x; test $SIDE = new || sleep 0.5'

[[diff.case]]
name = "lookup"
args = 'x; test $SIDE = old || sleep 0.2'

[[diff.case]]
name = "same"
args = "x"
"#,
    );
    let r = json(&dir, &[]);
    assert_eq!((&r["failed"], &r["speed"]), (&0.into(), &"faster".into()));
    let slower = r["slower_cases"].as_array().unwrap();
    assert_eq!(slower.len(), 1, "{r}");
    assert_eq!(slower[0]["input"], "lookup");
    assert!(slower[0]["ratio"].as_f64().unwrap() > 2.0, "{r}");

    let xml = dir.join("r.xml");
    let out = riir(&dir, &["--junit", xml.to_str().unwrap()]);
    let shown = String::from_utf8_lossy(&out.stdout);
    assert!(shown.contains("slower on 1 case(s): lookup"), "{shown}");
    let junit = std::fs::read_to_string(&xml).unwrap();
    assert!(junit.contains("slower on 1 case(s): lookup"), "{junit}");
    let md = riir(&dir, &["--markdown"]).stdout;
    let md = String::from_utf8_lossy(&md);
    assert!(md.contains("slower on 1 case(s): lookup"), "{md}");

    // One run is not a measurement.
    let r = json(&dir, &["--runs", "1"]);
    assert_eq!(r["slower_cases"], serde_json::json!([]), "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}
