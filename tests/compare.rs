//! End-to-end: what `diff` reports about the parts it does not compare, or compares loosely.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn riir(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("riir")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn text(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// `diff` in every format: terminal, Markdown, JUnit and JSON, plus the exit code.
struct Reports {
    code: Option<i32>,
    terminal: String,
    markdown: String,
    junit: String,
    json: Value,
}

fn reports(dir: &Path, args: &[&str]) -> Reports {
    let run = |extra: &[&str]| riir(dir, &[&["diff"], args, extra].concat());
    let terminal = run(&[]);
    let markdown = run(&["--markdown", "--junit", "junit.xml"]);
    let json = run(&["--json"]);
    assert_eq!(terminal.status.code(), json.status.code());
    Reports {
        code: terminal.status.code(),
        terminal: text(&terminal),
        markdown: String::from_utf8_lossy(&markdown.stdout).into_owned(),
        junit: std::fs::read_to_string(dir.join("junit.xml")).unwrap(),
        json: serde_json::from_slice(&json.stdout).unwrap(),
    }
}

fn project(name: &str, contract: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-compare-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "one\n").unwrap();
    std::fs::write(dir.join("corpus/b.txt"), "two\n").unwrap();
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    dir
}

#[test]
fn stderr_that_differs_is_reported_not_failed() {
    let contract = |stderr: &str| {
        format!(
            "[diff]\nold = \"cat {{}}; echo old >&2\"\nnew = \"cat {{}}; echo new >&2\"\n\
             inputs = [\"corpus\"]\nruns = 1\n{stderr}\n"
        )
    };
    let dir = project("stderr", &contract(""));
    let r = reports(&dir, &[]);
    assert_eq!(r.code, Some(0), "{}", r.terminal);
    let note = "stderr differs in 2 of 2 case(s) and is not compared. First, corpus/a.txt line 1: \
                old `old`, new `new`";
    for shown in [&r.terminal, &r.markdown, &r.junit] {
        assert!(shown.contains(note), "{shown}");
    }
    assert!(
        r.terminal
            .contains("Parity holds on every input, stderr aside."),
        "{}",
        r.terminal
    );
    assert_eq!(r.json["stderr_differs"], 2);
    assert_eq!(r.json["cases"][1]["stderr_diff"]["new"], "new");
    assert_eq!(r.json["cases"][1]["ok"], true);

    // A partial run counts the cases that ran.
    let part = riir(&dir, &["diff", "--case", "corpus/a.txt"]);
    let part = text(&part);
    assert!(part.contains("stderr differs in 1 of 1 case(s)"), "{part}");

    // The contract can settle it: any stderr will do…
    std::fs::write(dir.join("riir.toml"), contract("stderr = \"ignore\"")).unwrap();
    let r = reports(&dir, &[]);
    assert_eq!(r.code, Some(0));
    for shown in [&r.terminal, &r.markdown, &r.junit] {
        assert!(
            shown.contains("stderr differs in 2 of 2 case(s), ignored by the contract"),
            "{shown}"
        );
    }
    assert!(r.terminal.contains("Parity holds on every input. Ship"));
    assert_eq!(r.json["stderr_ignored"], true);

    // …or it is part of it, here and when the command line asks.
    let strict = |r: Reports| {
        assert_eq!(r.code, Some(1), "{}", r.terminal);
        assert!(r.terminal.contains("stderr differs at line 1"));
        assert!(!r.terminal.contains("not compared"), "{}", r.terminal);
        assert_eq!(r.json["stderr_differs"], 0);
    };
    strict(reports(&dir, &["--compare-stderr"]));
    std::fs::write(dir.join("riir.toml"), contract("stderr = \"strict\"")).unwrap();
    strict(reports(&dir, &[]));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn equal_or_masked_stderr_needs_no_note() {
    let dir = project(
        "quiet",
        r#"
[diff]
old = "cat {}; echo took 1ms >&2"
new = "cat {}; echo took 2ms >&2"
inputs = ["corpus"]
runs = 1
replace = [{ pattern = 'took \d+ms', with = "took <time>" }]
"#,
    );
    let r = reports(&dir, &[]);
    assert_eq!((r.code, &r.json["stderr_differs"]), (Some(0), &0.into()));
    assert!(!r.terminal.contains("stderr"), "{}", r.terminal);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_unstable_program_gets_the_mask_for_what_changed() {
    // Prints another pid on each run, next to a number that doesn't change.
    let contract = "[diff]\nold = \"echo pid $$ of 7; cat {}\"\nnew = \"echo pid $$ of 7; cat {}\"\n\
                    inputs = [\"corpus\"]\nruns = 2\n";
    let dir = project("suggest", contract);
    let r = reports(&dir, &[]);
    assert_eq!(r.code, Some(1), "{}", r.terminal);
    for shown in [&r.terminal, &r.markdown] {
        assert!(shown.contains("[[diff.replace]]"), "{shown}");
        assert!(shown.contains(r"pattern = 'pid \d+'"), "{shown}");
    }
    assert!(r.junit.contains("[[diff.replace]]"), "{}", r.junit);
    let mask = &r.json["suggested_replace"];
    assert_eq!(mask.as_array().unwrap().len(), 1, "{mask}");
    assert_eq!(mask[0]["with"], "pid <pid>");
    assert_eq!(mask[0]["case"], "corpus/a.txt");

    // Pasted as printed in the Markdown report, it settles the matter.
    let snippet = r.markdown.split("```toml\n").nth(1).unwrap();
    let snippet = snippet.split("```").next().unwrap();
    std::fs::write(dir.join("riir.toml"), format!("{contract}\n{snippet}")).unwrap();
    let r = reports(&dir, &[]);
    assert_eq!(r.code, Some(0), "{}", r.terminal);
    assert!(!r.terminal.contains("[[diff.replace]]\n"), "{}", r.terminal);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Two masks, one per format, would turn both into `<pid>` and hide that the port prints another text.
#[test]
fn a_mask_does_not_hide_that_the_port_prints_another_format() {
    let contract = "[diff]\nold = \"echo pid $$\"\nnew = \"echo pid=$$\"\nruns = 2\n[[diff.case]]\nname = \"x\"\n";
    let dir = project("format", contract);
    let r = reports(&dir, &[]);
    let mask = &r.json["suggested_replace"];
    assert_eq!(mask.as_array().unwrap().len(), 1, "{mask}");
    assert_eq!(mask[0]["pattern"], r"pid \d+");
    let snippet = r.markdown.split("```toml\n").nth(1).unwrap();
    let snippet = snippet.split("```").next().unwrap();
    std::fs::write(dir.join("riir.toml"), format!("{contract}\n{snippet}")).unwrap();
    let r = reports(&dir, &[]);
    assert_eq!(r.code, Some(1), "{}", r.terminal);
    assert_eq!(r.json["cases"][0]["first_diff"]["old"], "pid <pid>");
    assert_eq!(r.json["suggested_replace"], Value::Array(Vec::new()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_race_gets_no_mask() {
    // Counts its runs: the answer depends on when you ask, and no mask should hide that.
    let dir = project(
        "race",
        "[diff]\nold = \"echo x >> runs.txt; wc -l < runs.txt\"\nnew = \"cat {}\"\n\
         inputs = [\"corpus/a.txt\"]\nruns = 2\n",
    );
    let r = reports(&dir, &[]);
    assert_eq!(r.code, Some(1));
    assert!(
        r.terminal.contains("changes between runs"),
        "{}",
        r.terminal
    );
    assert!(!r.markdown.contains("```toml"), "{}", r.markdown);
    assert_eq!(r.json["suggested_replace"], Value::Array(Vec::new()));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_tolerance_says_how_much_it_accepted() {
    let dir = project(
        "deviation",
        "[diff]\nold = \"cat {}; echo 2.0000\"\nnew = \"cat {}; echo 2.0002\"\n\
         inputs = [\"corpus\"]\nruns = 1\nfloat_tolerance = 0.01\n",
    );
    let r = reports(&dir, &[]);
    assert_eq!(r.code, Some(0), "{}", r.terminal);
    let note = "largest difference accepted by float_tolerance: 1.0e-4, `2.0000` and `2.0002` \
                (corpus/a.txt, stdout line 2)";
    for shown in [&r.terminal, &r.markdown, &r.junit] {
        assert!(shown.contains(note), "{shown}");
    }
    let deviation = &r.json["comparison"]["largest_deviation"];
    assert_eq!(deviation["line"], 2);
    assert!(deviation["deviation"].as_f64().unwrap() < 1.1e-4);
    let _ = std::fs::remove_dir_all(&dir);
}
