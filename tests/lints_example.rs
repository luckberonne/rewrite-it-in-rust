//! The settings in `examples/lints` are read by clippy, and each finds what it is there for.

use std::path::Path;
use std::process::Command;

/// Code with each mistake, and the lint that has to see it.
const MISTAKES: &[(&str, &str)] = &[
    (
        "cast_possible_truncation",
        "pub fn a(x: u64) -> u8 { x as u8 }",
    ),
    ("cast_possible_wrap", "pub fn b(x: u32) -> i32 { x as i32 }"),
    ("cast_sign_loss", "pub fn d(x: i32) -> u32 { x as u32 }"),
    (
        "integer_division",
        "pub fn e(x: u32, y: u32) -> u32 { x / y }",
    ),
    (
        "iter_over_hash_type",
        "pub fn f(m: &std::collections::HashMap<u8, u8>) { for (k, v) in m { println!(\"{k}{v}\"); } }",
    ),
    ("string_slice", "pub fn g(s: &str) -> &str { &s[1..] }"),
    (
        "unwrap_used",
        "pub fn h(s: &str) -> u8 { s.parse().unwrap() }",
    ),
    ("panic", "pub fn i() { panic!(\"no\") }"),
    ("todo", "pub fn j() { todo!() }"),
    ("unimplemented", "pub fn k() { unimplemented!() }"),
    (
        "let_underscore_must_use",
        "pub fn l() { let _ = std::fs::remove_file(\"x\"); }",
    ),
    (
        "map_err_ignore",
        "pub fn m(s: &str) -> Result<u8, String> { s.parse().map_err(|_| String::new()) }",
    ),
    (
        "unused_result_ok",
        "pub fn n() { std::fs::remove_file(\"x\").ok(); }",
    ),
    (
        "allow_attributes_without_reason",
        "#[allow(dead_code)]\nfn o() {}",
    ),
    ("dbg_macro", "pub fn p() { dbg!(1); }"),
    (
        "disallowed_methods",
        "pub fn r(x: f64) -> f64 { x.round() }",
    ),
    (
        "disallowed_methods",
        "pub fn s(x: f32) -> f32 { x.round() }",
    ),
    (
        "disallowed_methods",
        "pub fn t() -> usize { std::env::args().count() }",
    ),
    (
        "disallowed_methods",
        "pub fn u(b: &[u8]) -> usize { String::from_utf8_lossy(b).len() }",
    ),
];

#[test]
fn each_lint_finds_its_mistake() {
    let clippy = Command::new("cargo").args(["clippy", "--version"]).output();
    if !clippy.is_ok_and(|o| o.status.success()) {
        return;
    }
    let from = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/lints");
    let lints = std::fs::read_to_string(from.join("Cargo.lints.toml")).unwrap();
    let dir = std::env::temp_dir().join(format!("riir-lints-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("src")).unwrap();
    std::fs::copy(from.join("clippy.toml"), dir.join("clippy.toml")).unwrap();
    let package =
        "[package]\nname = \"port\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n\n";
    std::fs::write(dir.join("Cargo.toml"), format!("{package}{lints}")).unwrap();
    let code: Vec<&str> = MISTAKES.iter().map(|m| m.1).collect();
    std::fs::write(dir.join("src/lib.rs"), code.join("\n")).unwrap();
    let out = Command::new("cargo")
        .args(["clippy", "--offline", "--message-format=json"])
        .current_dir(&dir)
        .env("CARGO_TARGET_DIR", dir.join("target"))
        .output()
        .unwrap();
    let error = String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success(), "{error}");
    let mut found: Vec<String> = String::from_utf8_lossy(&out.stdout)
        .lines()
        .filter_map(|l| serde_json::from_str::<serde_json::Value>(l).ok())
        .filter_map(|v| {
            let code = v["message"]["code"]["code"].as_str()?;
            Some(code.trim_start_matches("clippy::").to_string())
        })
        .collect();
    for (lint, code) in MISTAKES {
        let at = found.iter().position(|f| f == lint);
        assert!(at.is_some(), "{lint} did not see: {code}\n{found:?}");
        found.remove(at.unwrap());
    }
    // A name that clippy does not know, or that it no longer has.
    assert!(
        !found
            .iter()
            .any(|f| f.contains("unknown") || f.contains("renamed")),
        "{found:?}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
