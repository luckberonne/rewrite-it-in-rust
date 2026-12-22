//! End-to-end: matches that only the rules of the contract explain.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn project(name: &str, contract: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-evidence-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    std::fs::write(dir.join("in/x"), "x\n").unwrap();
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

#[test]
fn a_tolerance_does_not_reach_infinity() {
    let dir = project(
        "infinity",
        r#"
[diff]
old = "echo total 5.25 #"
new = "echo total 1e999 #"
inputs = ["in"]
float_tolerance = 1e-9
"#,
    );
    let out = riir(&dir, &["--json"]);
    assert_eq!(out.status.code(), Some(1));
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["failed"], 1, "{r}");
    assert_eq!(r["cases"][0]["first_diff"]["new"], "total 1e999", "{r}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_mask_over_all_of_stderr_is_not_parity() {
    let dir = project(
        "stderr",
        r#"
[diff]
old = "echo bad line 3 >&2 #"
new = "echo panicked >&2 #"
inputs = ["in"]
compare_stderr = true
replace = [{ pattern = '(?m)^(bad|pan).*$', with = "_" }]
"#,
    );
    let xml = dir.join("r.xml");
    let hides = "The contract hides a whole output in every case";
    let check = |outputs: &str| {
        let out = riir(&dir, &["--junit", xml.to_str().unwrap()]);
        let shown = String::from_utf8_lossy(&out.stdout);
        assert!(shown.contains(outputs), "{shown}");
        assert!(shown.contains("in/x (stderr)"), "{shown}");
        assert!(shown.contains(hides), "{shown}");
        assert!(!shown.contains("Parity holds"), "{shown}");
        let junit = std::fs::read_to_string(&xml).unwrap();
        assert!(junit.contains(hides), "{junit}");
        let md = riir(&dir, &["--markdown"]).stdout;
        let md = String::from_utf8_lossy(&md);
        assert!(md.contains("### ⚠️") && md.contains(hides), "{md}");
    };
    check("(stdout 0 of 0, stderr 3 of 8)");
    // The same next to a stdout that is compared.
    let contract = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        contract.replace("\"echo", "\"echo ok; echo"),
    )
    .unwrap();
    check("(stdout 2 of 2, stderr 3 of 8)");
    let _ = std::fs::remove_dir_all(&dir);
}
