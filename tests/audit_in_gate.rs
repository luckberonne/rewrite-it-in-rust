//! End to end: `audit --original` says what the gate's audit would fail on.

use std::path::Path;
use std::process::Command;

fn audit(dir: &Path, extra: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "audit", "."])
        .args(extra)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

#[test]
fn a_project_with_a_contract_shows_what_the_gate_would_refuse() {
    let dir = std::env::temp_dir().join(format!("riir-in-gate-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (file, text) in [
        (
            "Cargo.toml",
            "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2024\"\n",
        ),
        (
            "src/main.rs",
            "fn main() {\n    let _ = std::process::Command::new(\"python3\").arg(\"legacy/tool.py\").output();\n}\n",
        ),
        ("legacy/tool.py", "print('a tool')\n"),
    ] {
        std::fs::create_dir_all(dir.join(file).parent().unwrap()).unwrap();
        std::fs::write(dir.join(file), text).unwrap();
    }
    let (_, shown) = audit(&dir, &["--original", "legacy"]);
    assert!(!shown.contains("The gate's"), "no contract: {shown}");

    std::fs::write(
        dir.join("riir.toml"),
        "[gate]\noriginal = \"legacy\"\nruns = [\"git\"]\n[diff]\nold = 'python3 legacy/tool.py'\nnew = 'p'\n",
    )
    .unwrap();
    let (code, shown) = audit(&dir, &["--original", "legacy"]);
    assert_eq!(code, Some(0), "the flags decide: {shown}");
    for says in [
        "The gate's `audit` check",
        "src/main.rs starts a process",
        "runs the original",
    ] {
        assert!(shown.contains(says), "{says}: {shown}");
    }
    let (_, json) = audit(&dir, &["--original", "legacy", "--json"]);
    let value: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(
        !value["gate_audit"].as_array().unwrap().is_empty(),
        "{json}"
    );
    // Whether `git` was pinned is not known without a base: the line says what does not count.
    assert!(shown.contains("`runs = [\"git\"]`"), "{shown}");
    assert!(
        shown.contains("added after the pin does not count"),
        "{shown}"
    );

    let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    let skipped = toml.replace(
        "[gate]",
        "[gate]\nskip = [{ check = \"audit\", reason = \"it wraps the tool\" }]",
    );
    std::fs::write(dir.join("riir.toml"), skipped).unwrap();
    let (_, shown) = audit(&dir, &["--original", "legacy"]);
    assert!(
        shown.contains("n/a declared not applicable: it wraps the tool"),
        "{shown}"
    );
    assert!(
        !shown.contains("src/main.rs starts a process that"),
        "{shown}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}
