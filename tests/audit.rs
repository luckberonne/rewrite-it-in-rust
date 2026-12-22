//! End-to-end: `cargo riir audit` on small ports written to a temporary directory.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn audit(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "audit"])
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn json(dir: &Path, args: &[&str]) -> serde_json::Value {
    let out = audit(dir, &[args, &["--json"]].concat());
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
}

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-audit-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (path, text) in files {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    dir
}

#[test]
fn only_code_that_ships_is_audited() {
    let dir = project(
        "ships",
        &[
            (
                "src/main.rs",
                "mod fuzz;\nmod run;\n#[cfg(all(test, unix))]\nmod helpers;\n#[test]\nfn t() { None::<u8>.unwrap(); }\nfn main() { run::go() }\n",
            ),
            // Production code, whatever its directory is called.
            ("src/fuzz/mod.rs", "pub fn f() { None::<u8>.unwrap(); }\n"),
            (
                "src/run.rs",
                "use std::process::Command as Cmd;\npub fn go() {\n    Cmd::new(\"python3\");\n}\n",
            ),
            ("src/helpers.rs", "fn h() { None::<u8>.unwrap(); }\n"),
            ("src/run_test.rs", "fn r() { None::<u8>.unwrap(); }\n"),
        ],
    );
    let r = json(&dir, &[]);
    assert_eq!(r["files"], 3);
    assert_eq!(r["test_files_skipped"], 2);
    assert_eq!(r["counts"]["unwrap_expect"], 1);
    assert_eq!(r["worst"][0]["path"], "src/fuzz/mod.rs");
    assert_eq!(r["spawns"], serde_json::json!(["src/run.rs:3"]));
    assert_eq!(audit(&dir, &["--max-spawns", "0"]).status.code(), Some(1));
    assert!(audit(&dir, &["--max-spawns", "1"]).status.success());
    let _ = std::fs::remove_dir_all(&dir);
}
