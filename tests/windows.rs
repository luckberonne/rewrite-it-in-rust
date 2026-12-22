//! `diff` runs its commands through cmd on Windows, which has its own quoting rules.
#![cfg(windows)]

use std::process::Command;

const RUN: &str = r#"{"time":0,"commit":null,"total":1,"matched":1,"accepted":0,"failed":0,"speedup":null,"speed":null}"#;

/// `type` is part of cmd; cargo-riir parses its own command line like any other program. Both must
/// get the path of the input as it is, and run in the contract's directory.
#[test]
fn programs_get_the_input_path_unmangled() {
    let exe = env!("CARGO_BIN_EXE_cargo-riir");
    let dir = std::env::temp_dir().join(format!("riir & cmd {}", std::process::id()));
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a & b.jsonl"), RUN).unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        format!(
            "[diff]\nold = 'type {{}}'\nnew = '\"{exe}\" status --json {{}}'\ninputs = ['corpus']\nruns = 1\n"
        ),
    )
    .unwrap();
    let diff = |args: &[&str]| -> serde_json::Value {
        let out = Command::new(exe)
            .args(["diff", "--json"])
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap();
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
    };

    // Each program read the file: one prints it, the other prints it formatted.
    let report = diff(&[]);
    let first = &report["cases"][0]["first_diff"];
    assert_eq!(first["old"], RUN, "{report}");
    assert_eq!(first["new"], "[", "{report}");

    let same = format!("\"{exe}\" status --json {{}}");
    let report = diff(&["--old", &same]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(report["matched"], 1, "{report}");
    assert_eq!(report["nothing_compared"], false, "{report}");
}
