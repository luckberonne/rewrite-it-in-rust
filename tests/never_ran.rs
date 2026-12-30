//! End-to-end: a program that can't run in any case is named, and nothing is made of the inputs.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

fn riir(dir: &Path, args: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let text = [out.stdout, out.stderr].concat();
    (
        out.status.code(),
        String::from_utf8_lossy(&text).into_owned(),
    )
}

fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-never-ran-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "hello\n").unwrap();
    std::fs::write(dir.join("corpus/b.txt"), "world\n").unwrap();
    dir
}

/// `diff` of the two commands over the corpus, with generated inputs.
fn diff(dir: &Path, old: &str, new: &str, more: &[&str]) -> (Option<i32>, String) {
    let args = [
        "diff", "--old", old, "--new", new, "--inputs", "corpus", "--fuzz", "8", "--seed", "1",
    ];
    riir(dir, &[&args[..], more].concat())
}

fn json(dir: &Path, old: &str, new: &str) -> Value {
    let (_, text) = diff(dir, old, new, &["--json"]);
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

fn names(report: &Value) -> Vec<&str> {
    let never = report["never_ran"]
        .as_array()
        .map_or(&[][..], Vec::as_slice);
    never.iter().filter_map(|n| n["program"].as_str()).collect()
}

#[test]
fn a_missing_program_is_named_and_no_finding_is_kept() {
    let dir = project("missing");
    std::fs::write(dir.join("noexec.sh"), "echo x\n").unwrap();
    std::fs::write(dir.join("nointerp.sh"), "#!/riir/no/interpreter\n").unwrap();
    Command::new("chmod")
        .args(["+x", "nointerp.sh"])
        .current_dir(&dir)
        .status()
        .unwrap();
    for (old, new, missing) in [
        ("./gone {}", "cat {}", &["old"][..]),
        ("cat {}", "./gone {}", &["new"]),
        ("./gone {}", "./gone-too {}", &["old", "new"]),
        ("./noexec.sh {}", "cat {}", &["old"]),
        ("cat {}", "./nointerp.sh {}", &["new"]),
        ("riir-no-such-interpreter t.py {}", "cat {}", &["old"]),
    ] {
        for more in [&[][..], &["--no-shrink"]] {
            let (code, text) = diff(&dir, old, new, more);
            assert_eq!(code, Some(1), "{old} | {new}: {text}");
            assert!(text.contains("Nothing was compared."), "{text}");
            for program in missing {
                let named = format!("`{program}` could not run in any case: `");
                assert!(text.contains(&named), "{text}");
                let check = format!("Check `{program}` in riir.toml or --{program}");
                assert!(text.contains(&check), "{text}");
            }
            assert!(!text.contains("fix them, then move"), "{text}");
            assert!(!text.contains("[[diff.replace]]"), "{text}");
            assert!(!dir.join(".riir/findings").exists(), "{old} | {new}");
        }
        let report = json(&dir, old, new);
        assert_eq!(names(&report), missing, "{report:#}");
        assert_eq!(report["failed"], 10, "{report:#}");
        assert_eq!(report["fuzz"]["failed"], 8, "{report:#}");
        assert!(report["fuzz"]["findings"].is_null(), "{report:#}");
        for format in [&["--markdown"][..], &["--junit", "out.xml"]] {
            let (_, mut text) = diff(&dir, old, new, format);
            text.push_str(&std::fs::read_to_string(dir.join("out.xml")).unwrap_or_default());
            assert!(text.contains("Nothing was compared."), "{text}");
        }
        std::fs::remove_file(dir.join("out.xml")).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_program_that_runs_in_some_cases_keeps_its_findings() {
    let dir = project("some");
    // It can't go on unless the input is that of the first case.
    std::fs::write(
        dir.join("half.sh"),
        "case $(cat \"$1\") in hello) cat \"$1\";; *) riir-no-such-tool;; esac\n",
    )
    .unwrap();
    for (old, new) in [("sh half.sh {}", "cat {}"), ("cat {}", "sh half.sh {}")] {
        let report = json(&dir, old, new);
        assert!(names(&report).is_empty(), "{report:#}");
        assert_eq!(report["fuzz"]["findings"], ".riir/findings", "{report:#}");
        assert!(dir.join(".riir/findings").is_dir());
        std::fs::remove_dir_all(dir.join(".riir")).unwrap();
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_preparation_that_always_fails_is_not_the_programs() {
    let dir = project("before");
    let contract = "[diff]\nold = \"cat\"\nnew = \"cat\"\ncwd = \"fresh\"\nruns = 1\n[[diff.case]]\nname = \"x\"\nbefore = \"exit 3\"\n";
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    let (code, text) = riir(&dir, &["diff"]);
    assert_eq!(code, Some(1), "{text}");
    assert!(
        text.contains("Neither program could run in any case: the preparation failed"),
        "{text}"
    );
    assert!(!text.contains("Check `old`"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn growing_and_listing_say_the_same() {
    let dir = project("modes");
    for (old, new, missing) in [
        ("./gone {}", "cat {}", "old"),
        ("cat {}", "./gone {}", "new"),
        ("./gone {}", "./gone {}", "old"),
    ] {
        let args = ["diff", "--old", old, "--new", new, "--inputs", "corpus"];
        let named = format!("`{missing}` could not run in any case");
        let (code, text) = riir(&dir, &[&args[..], &["--grow", "1"]].concat());
        assert_eq!(code, Some(2), "{text}");
        assert!(text.contains(&named), "{text}");
        let listing = ["--known", "k.toml", "--update-known", "--allow-new"];
        let (code, text) = riir(&dir, &[&args[..], &listing].concat());
        assert_eq!(code, Some(1), "{text}");
        assert!(text.contains(&named), "{text}");
        assert!(!text.contains("fix what broke"), "{text}");
        let list = std::fs::read_to_string(dir.join("k.toml")).unwrap_or_default();
        assert!(!list.contains("corpus/a.txt"), "{list}");
        let _ = std::fs::remove_file(dir.join("k.toml"));
    }
    // The original alone runs in these two, and can't be recorded or checked against itself.
    for more in [&["--save-old", "rec.jsonl"][..], &["--self-check"]] {
        let args = ["diff", "--old", "./gone {}", "--inputs", "corpus"];
        let (code, text) = riir(&dir, &[&args[..], more].concat());
        assert_ne!(code, Some(0), "{text}");
        assert!(
            text.contains("the original command not found or not executable"),
            "{text}"
        );
        assert!(!dir.join("rec.jsonl").exists());
    }
    let _ = std::fs::remove_dir_all(&dir);
}
