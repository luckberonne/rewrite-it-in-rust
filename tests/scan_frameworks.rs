//! End-to-end: vendored test frameworks and libraries are not first targets, and headers come after modules.

use std::path::PathBuf;
use std::process::Command;

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-frameworks-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (rel, content) in files {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    dir
}

fn scan(dir: &PathBuf, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "scan"])
        .arg(dir)
        .args(args)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout).unwrap()
}

const GREATEST: &str =
    "/*\n * Copyright (c) 2011-2021 Scott Vokes\n */\n#ifndef GREATEST_H\n#define GREATEST_H\n";

fn heatshrink(extra: &[(&str, &str)]) -> Vec<(String, String)> {
    let body = "int step(int x) { return x + 1; }\n".repeat(40);
    let mut files = vec![
        (
            "heatshrink_common.h".to_string(),
            "#define HS 1\n".to_string(),
        ),
        (
            "heatshrink_config.h".to_string(),
            "#define CFG 1\n".to_string(),
        ),
        (
            "heatshrink_decoder.h".to_string(),
            "#include \"heatshrink_common.h\"\n#include \"heatshrink_config.h\"\nint step(int);\n"
                .to_string(),
        ),
        (
            "heatshrink_decoder.c".to_string(),
            format!("#include \"heatshrink_decoder.h\"\n{body}"),
        ),
        (
            "test_heatshrink.c".to_string(),
            format!("#include \"greatest.h\"\n#include \"heatshrink_decoder.h\"\n{body}"),
        ),
    ];
    files.extend(extra.iter().map(|(a, b)| (a.to_string(), b.to_string())));
    files
}

fn written(files: &[(String, String)]) -> Vec<(&str, &str)> {
    files
        .iter()
        .map(|(a, b)| (a.as_str(), b.as_str()))
        .collect()
}

#[test]
fn a_framework_that_only_tests_include_is_left_out_and_said() {
    let body = "int g;\n".repeat(600);
    let files = heatshrink(&[("greatest.h", &format!("{GREATEST}{body}"))]);
    let dir = project("greatest", &written(&files));
    let text = scan(&dir, &[]);
    assert!(
        text.contains("greatest.h left out, 602 lines: vendored test framework"),
        "{text}"
    );
    let firsts = text.split("First targets").nth(1).unwrap_or("");
    let firsts = firsts.split("\n\n").next().unwrap_or("");
    assert!(!firsts.contains("greatest"), "{text}");
    // The module is named before the headers without code.
    let decoder = firsts.find("heatshrink_decoder");
    let common = firsts.find("heatshrink_common");
    assert!(
        decoder.is_some() && (common.is_none() || decoder < common),
        "{text}"
    );
    // `--all-dirs` counts everything.
    let all = scan(&dir, &["--all-dirs"]);
    assert!(!all.contains("greatest.h left out"), "{all}");
}

#[test]
fn a_header_that_code_includes_stays() {
    // The same text, included by a file that is not a test: this project may be the framework.
    let files = heatshrink(&[
        ("greatest.h", GREATEST),
        (
            "runner.c",
            "#include \"greatest.h\"\nint run(void) { return 0; }\n",
        ),
    ]);
    let dir = project("framework-itself", &written(&files));
    let text = scan(&dir, &[]);
    assert!(!text.contains("greatest.h left out"), "{text}");
}

#[test]
fn stb_libraries_say_what_they_are_and_are_left_out() {
    let stb = "/* stb_image - v2.28 - public domain image loader */\nint load(void);\n";
    let files = heatshrink(&[("greatest.h", GREATEST), ("stb_image.h", stb)]);
    let dir = project("stb", &written(&files));
    let text = scan(&dir, &[]);
    assert!(text.contains("stb_image.h left out"), "{text}");
    assert!(text.contains("single-header library"), "{text}");
}

#[test]
fn a_vendored_stb_library_is_a_dependency_to_replace() {
    let stb = "/* stb_image - v2.28 - public domain image loader */\n#ifndef STBI_H\n#define STBI_H\nint stbi_load(void);\n#endif\n";
    let dir = project(
        "stb-dependency",
        &[
            ("stb_image.h", stb),
            (
                "img.c",
                "#include \"stb_image.h\"\nint load(void) { return stbi_load(); }\n",
            ),
        ],
    );
    let json: serde_json::Value = serde_json::from_str(&scan(&dir, &["--json"])).unwrap();
    let dep = json["dependencies"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["name"] == "stb_image")
        .unwrap_or_else(|| panic!("{json}"));
    assert!(
        dep["crates"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c == "image"),
        "{dep}"
    );
    assert!(scan(&dir, &[]).contains("a dependency to replace"));
}
