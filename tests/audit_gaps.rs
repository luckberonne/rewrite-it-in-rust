//! `cargo riir audit` lists what the port leaves undone, and `--max-gaps` gates it.

use std::process::Command;

fn project(name: &str, code: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-audit-gaps-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::write(dir.join("src/lib.rs"), code).unwrap();
    dir
}

fn audit(dir: &std::path::Path, extra: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("audit")
        .arg(dir)
        .args(extra)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn certain_gaps_are_listed_and_gated_but_do_not_lower_the_score() {
    let dir = project(
        "list",
        "pub fn a() -> u8 {\n    todo!()\n}\n// simplified: ascii only\npub fn b() -> u8 {\n    1\n}\n",
    );
    let (code, out, _) = audit(&dir, &[]);
    assert_eq!(code, 0);
    assert!(out.contains("Gaps: 1 certain, 1 to read"), "{out}");
    assert!(
        out.contains("src/lib.rs:2") && out.contains("`todo!` in `a`"),
        "{out}"
    );
    let (code, _, err) = audit(&dir, &["--max-gaps", "0"]);
    assert_eq!(code, 1);
    assert!(
        err.contains("1 certain gap(s) in the port (max 0)"),
        "{err}"
    );
    let (code, ..) = audit(&dir, &["--max-gaps", "1"]);
    assert_eq!(code, 0);
    let (_, json, _) = audit(&dir, &["--json"]);
    assert!(
        json.contains("\"kind\": \"todo\"") && json.contains("\"certain\": true"),
        "{json}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_port_without_gaps_prints_no_section() {
    let dir = project("clean", "pub fn a() -> u8 {\n    1\n}\n");
    let (code, out, _) = audit(&dir, &["--max-gaps", "0"]);
    assert_eq!(code, 0, "{out}");
    assert!(!out.contains("Gaps:"), "{out}");
    let (_, json, _) = audit(&dir, &["--json"]);
    assert!(
        !json.contains("\"gaps\""),
        "a field that is empty is not there"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
