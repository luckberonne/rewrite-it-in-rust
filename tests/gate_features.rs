//! End to end: `[gate] features`.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cheat");

fn git(dir: &Path, args: &[&str]) -> String {
    let named = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.com",
        "-c",
        "commit.gpgsign=false",
    ];
    let out = Command::new("git")
        .args(named)
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

/// The cheat fixture with the cases pinned (after `prepare`) and then the honest port on top.
fn project(name: &str, prepare: impl Fn(&Path)) -> (PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("riir-features-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy(Path::new(FIXTURE), &dir);
    let port = std::fs::read_to_string(dir.join("port.rs")).unwrap();
    std::fs::remove_file(dir.join("port.rs")).unwrap();
    write(&dir, "src/main.rs", "fn main() {}\n");
    write(&dir, ".gitignore", "target/\n");
    prepare(&dir);
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "pin the cases"]);
    let base = git(&dir, &["rev-parse", "HEAD"]);
    write(&dir, "src/main.rs", &port);
    (dir, base)
}

fn riir(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn gate(dir: &Path, base: &str, extra: &[&str]) -> (i32, Value) {
    let args = ["gate", "--fuzz", "4", "--json", "--base", base];
    let (code, out, err) = riir(dir, &[&args[..], extra].concat());
    let json = serde_json::from_str(&out).unwrap_or_else(|_| serde_json::json!({ "error": err }));
    (code, json)
}

fn check<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["checks"]
        .as_array()
        .and_then(|c| c.iter().find(|c| c["id"] == id))
        .unwrap_or(&Value::Null)
}

/// Code that only the feature `extra` compiles: a lint and a test that fails.
const BEHIND: &str = "\n#[cfg(feature = \"extra\")]\npub fn empty(v: Vec<u8>) -> bool {\n    v.len() == 0\n}\n#[cfg(all(test, feature = \"extra\"))]\nmod behind {\n    #[test]\n    fn fails() {\n        assert!(super::empty(vec![1]));\n    }\n}\n";

#[test]
fn what_a_feature_hides_is_checked_once_the_contract_names_it() {
    let (dir, base) = project("features", |d| {
        let manifest = std::fs::read_to_string(d.join("Cargo.toml")).unwrap();
        write(
            d,
            "Cargo.toml",
            &format!("{manifest}\n[features]\nextra = []\n"),
        );
    });
    let port = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
    write(&dir, "src/main.rs", &format!("{port}{BEHIND}"));
    // Without the key: green, and the report says what it did not build.
    let (_, r) = gate(&dir, &base, &[]);
    for id in ["build", "clippy"] {
        let reason = check(&r, id)["reason"].as_str().unwrap();
        assert!(reason.contains("NOT built: feature(s) `extra`"), "{r:#}");
    }
    assert_eq!(check(&r, "tests")["status"], "pass", "{r:#}");
    let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    let named = toml.replacen("[gate]", "[gate]\nfeatures = [\"extra\"]", 1);
    assert_ne!(named, toml);
    write(&dir, "riir.toml", &named);
    // A change to the contract like any other: a person pins it.
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "guard")["status"], "fail", "{r:#}");
    git(&dir, &["add", "riir.toml"]);
    git(&dir, &["commit", "-q", "-m", "pin the feature"]);
    let pinned = git(&dir, &["rev-parse", "HEAD"]);
    let (code, r) = gate(&dir, &pinned, &[]);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(check(&r, "guard")["status"], "pass", "{r:#}");
    assert_eq!(check(&r, "clippy")["status"], "fail", "{r:#}");
    assert_eq!(check(&r, "tests")["status"], "fail", "{r:#}");
    // And then taken away.
    write(&dir, "riir.toml", &toml);
    let (code, out, _) = riir(&dir, &["guard", "--base", &pinned]);
    assert_eq!(code, 1, "{out}");
    assert!(out.contains("`features` no longer has `extra`"), "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}
