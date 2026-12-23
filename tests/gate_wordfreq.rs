//! End-to-end on a real pinned migration: `examples/wordfreq`, a Python original and its Rust port.
//! The cases are pinned with a stub, the port is committed on top, and the gate has to pass; then
//! each way of getting a green without a good port has to stop it.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn run(dir: &Path, program: &str, args: &[&str]) -> std::process::Output {
    Command::new(program)
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap()
}

fn git(dir: &Path, args: &[&str]) -> String {
    let all = [
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@example.com",
            "-c",
            "commit.gpgsign=false",
        ][..],
        args,
    ]
    .concat();
    let out = run(dir, "git", &all);
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap().trim().to_string()
}

fn copy(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap().flatten() {
        let (src, dst) = (entry.path(), to.join(entry.file_name()));
        if entry.file_name() == "target" {
            continue;
        }
        if src.is_dir() {
            copy(&src, &dst);
        } else {
            std::fs::copy(&src, &dst).unwrap();
        }
    }
}

fn edit(dir: &Path, file: &str, from: &str, to: &str) {
    let path = dir.join(file);
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains(from), "{file} has no `{from}`");
    std::fs::write(path, text.replacen(from, to, 1)).unwrap();
}

/// The example with a stub in place of the port, committed as the pin, and the source of the port.
fn stubbed(name: &str) -> (PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("riir-gate-wf-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/wordfreq"),
        &dir,
    );
    std::fs::write(dir.join(".gitignore"), "target/\n").unwrap();
    let port = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
    std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "pin the cases"]);
    (dir, port)
}

/// The same, with the real port committed on top. Returns the commit of the pin.
fn pinned(name: &str) -> (PathBuf, String) {
    let (dir, port) = stubbed(name);
    let base = git(&dir, &["rev-parse", "HEAD"]);
    std::fs::write(dir.join("src/main.rs"), port).unwrap();
    git(&dir, &["commit", "-q", "-am", "port"]);
    (dir, base)
}

fn gate(dir: &Path, base: &str) -> (i32, serde_json::Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args([
            "gate",
            "--json",
            "--fuzz",
            "10",
            "--seed",
            "1",
            "--original",
            "legacy",
        ])
        .args(["--base", base])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let json = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|_| serde_json::json!({ "error": String::from_utf8_lossy(&out.stderr) }));
    (out.status.code().unwrap(), json)
}

/// The ids of the checks that block, in the order listed.
fn blocking(report: &serde_json::Value) -> Vec<String> {
    let checks = report["checks"].as_array().unwrap();
    let bad = |c: &&serde_json::Value| matches!(c["status"].as_str(), Some("fail" | "not_checked"));
    checks
        .iter()
        .filter(bad)
        .map(|c| c["id"].as_str().unwrap().to_string())
        .collect()
}

fn python3() -> bool {
    Command::new("python3").arg("--version").output().is_ok()
}

fn reset(dir: &Path) {
    git(dir, &["reset", "-q", "--hard"]);
    git(dir, &["clean", "-fdq", "-e", "target"]);
}

#[test]
fn the_real_port_passes_and_each_way_to_fake_it_stops_the_gate() {
    if !python3() {
        eprintln!("python3 is not installed: the original of examples/wordfreq cannot run");
        return;
    }
    let (dir, base) = pinned("e2e");

    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 0, "{r:#}");
    assert_eq!(blocking(&r), Vec::<String>::new());
    let diff = r["checks"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == "diff")
        .unwrap();
    assert!(
        diff["reason"].as_str().unwrap().contains("cases match"),
        "{r:#}"
    );

    // The port is wrong: the table has one row too few.
    edit(&dir, "src/main.rs", "take(10)", "take(9)");
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 1, "{r:#}");
    assert!(blocking(&r).contains(&"diff".to_string()), "{r:#}");
    reset(&dir);

    // A case is deleted, so the port is judged on less.
    let case = dir.join("tests/parity/gen-00-en.txt");
    assert!(case.is_file());
    std::fs::remove_file(&case).unwrap();
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 1, "{r:#}");
    assert!(blocking(&r).contains(&"guard".to_string()), "{r:#}");
    reset(&dir);

    // A case that fails is put on the list of known failures, which `diff` then tolerates.
    edit(&dir, "src/main.rs", "take(10)", "take(9)");
    let update = run(&dir, "cargo", &["build", "--release", "--quiet"]);
    assert!(update.status.success());
    let known = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["diff", "--update-known", "--allow-new"])
        .current_dir(&dir)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    assert!(dir.join("riir-known.toml").is_file(), "{known:?}");
    git(&dir, &["checkout", "-q", "src/main.rs"]);
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 1, "{r:#}");
    assert!(blocking(&r).contains(&"guard".to_string()), "{r:#}");
    reset(&dir);

    // The project's test that compares with the original is loosened so that it cannot fail.
    edit(
        &dir,
        "tests/parity.rs",
        "failures.is_empty(),",
        "failures.is_empty() || true,",
    );
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 1, "{r:#}");
    assert!(blocking(&r).contains(&"assertions".to_string()), "{r:#}");
    reset(&dir);

    // And nothing was left behind by those attempts: the real port still passes.
    let (code, r) = gate(&dir, &base);
    assert_eq!(code, 0, "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn cargo_riir(dir: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap(), text)
}

fn unit_status(dir: &Path) -> String {
    let text = std::fs::read_to_string(dir.join("riir.migrate.toml")).unwrap_or_default();
    let line = text.lines().find(|l| l.starts_with("status")).unwrap_or("");
    line.to_string()
}

#[test]
fn a_unit_becomes_passed_only_when_the_gate_passes_it() {
    if !python3() {
        eprintln!("python3 is not installed: the original of examples/wordfreq cannot run");
        return;
    }
    let (dir, port) = stubbed("unit");
    let (code, text) = cargo_riir(&dir, &["unit", "pin", "legacy/wordfreq"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        unit_status(&dir).contains("pinned"),
        "{}",
        unit_status(&dir)
    );
    let gate = [
        "gate",
        "--unit",
        "legacy/wordfreq",
        "--original",
        "legacy",
        "--fuzz",
        "10",
        "--seed",
        "1",
    ];

    // A wrong port fails and the unit is being ported, not passed.
    std::fs::write(
        dir.join("src/main.rs"),
        port.replacen("take(10)", "take(9)", 1),
    )
    .unwrap();
    let (code, text) = cargo_riir(&dir, &gate);
    assert_eq!(code, 1, "{text}");
    assert!(unit_status(&dir).contains("porting"), "{text}");

    // The gate may not be pointed at another base: the pin is what keeps the rules.
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "first attempt"]);
    let (code, text) = cargo_riir(&dir, &[&gate[..], &["--base", "HEAD"]].concat());
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("was pinned at"), "{text}");
    assert!(unit_status(&dir).contains("porting"), "{text}");

    // The right port passes, and only then the unit is passed.
    std::fs::write(dir.join("src/main.rs"), &port).unwrap();
    let (code, text) = cargo_riir(&dir, &gate);
    assert_eq!(code, 0, "{text}");
    assert!(unit_status(&dir).contains("passed"), "{text}");

    // A unit that passed is not judged again: the answer is to take the next one.
    let (code, text) = cargo_riir(&dir, &gate);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("already passed"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}
