//! End-to-end: the last word of `diff`. Several checks look at a run once all its cases are done, and
//! whatever they find has to reach the counts, the exit status and the closing line.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn riir(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("diff")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn project(name: &str, contract: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-verdict-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    std::fs::write(dir.join("in/a"), "one\n").unwrap();
    std::fs::write(dir.join("in/b"), "two\n").unwrap();
    std::fs::write(dir.join("riir.toml"), format!("[diff]\n{contract}")).unwrap();
    dir
}

/// Exit status 0 and a warning instead of "Parity holds".
const MOSTLY: i32 = -1;

const ACCEPT_A: &str = "\n[[diff.accept]]\ncase = 'in/a'\nreason = 'on purpose'\n";

#[test]
fn what_is_found_after_the_last_case_reaches_the_verdict() {
    let same = "old = 'cat {}'\nnew = 'cat {}'\ninputs = ['in']\nruns = 1\n";
    let fails = "old = 'exit 3'\nnew = 'exit 3'\ninputs = ['in']\nruns = 1\n";
    // One case prints, the other only fails.
    let quiet = "old = 'grep one {}'\nnew = 'grep one {}'\ninputs = ['in']\nruns = 1\n";
    let changed = "old = 'cat {}'\nnew = 'tr o 0 < {}'\ninputs = ['in/a']\nruns = 1\n";
    let typo = "files = { compare = ['out.jsn'] }\n";
    let table: [(&str, String, &[&str], i32, &str); 12] = [
        ("matches", same.into(), &[], 0, "Parity holds"),
        ("nothing", fails.into(), &[], 1, "Nothing was compared"),
        (
            "nothing-accepted",
            format!("{fails}{ACCEPT_A}"),
            &[],
            1,
            "Nothing was compared",
        ),
        ("one-quiet", quiet.into(), &[], 0, "Parity holds"),
        // Generated inputs that both reject outnumber the case with an output.
        (
            "mostly-quiet",
            quiet.into(),
            &["--fuzz", "20", "--seed", "1"],
            MOSTLY,
            "most matches compare only the exit code",
        ),
        (
            "unwritten",
            format!("{same}{typo}"),
            &[],
            1,
            "Not a port yet",
        ),
        (
            "unwritten-accepted",
            format!("{changed}{typo}{ACCEPT_A}"),
            &[],
            1,
            "Not a port yet",
        ),
        (
            "unwritten-fuzz",
            format!("{same}{typo}"),
            &["--fuzz", "9", "--seed", "1"],
            1,
            "Not a port yet",
        ),
        (
            "partial",
            same.into(),
            &["--case", "in/a"],
            3,
            "only 1 of 2 cases ran",
        ),
        (
            "partial-unwritten",
            format!("{same}{typo}"),
            &["--case", "in/a"],
            3,
            "only 1 of 2 cases ran",
        ),
        (
            "accepted",
            format!("{changed}{ACCEPT_A}"),
            &[],
            0,
            "Parity holds, with 1 accepted",
        ),
        (
            "accepted-broken",
            format!(
                "{}{ACCEPT_A}",
                changed.replace("tr o 0 < {}", "echo; exit 101")
            ),
            &[],
            1,
            "Not a port yet",
        ),
    ];
    for (name, contract, args, code, closing) in table {
        let dir = project(name, &contract);
        let shown = riir(&dir, args);
        let text = String::from_utf8_lossy(&shown.stdout).into_owned();
        let green = code == 0;
        let code = code.max(0);
        assert_eq!(shown.status.code(), Some(code), "{name}: {text}");
        assert_eq!(text.contains("Parity holds"), green, "{name}: {text}");
        assert!(text.contains(closing), "{name}: {text}");
        {
            let out = riir(&dir, &[&["--json"], args].concat());
            assert_eq!(out.status.code(), Some(code), "{name}");
            let r: Value = serde_json::from_slice(&out.stdout).unwrap();
            let n = |v: &Value| v.as_u64().unwrap_or(0);
            assert_eq!(
                n(&r["matched"])
                    + n(&r["accepted"])
                    + n(&r["failed"])
                    + n(&r["partial"]["not_run"]),
                n(&r["total"]),
                "{name}: {r}"
            );
            let cases = r["cases"].as_array().unwrap();
            let bad = |c: &&Value| c["ok"] == false && c["accepted"].is_null();
            assert_eq!(
                cases.iter().filter(bad).count() as u64,
                n(&r["failed"]),
                "{name}"
            );
            assert_eq!(n(&r["failed"]) > 0, code == 1, "{name}: {r}");
            let md = riir(&dir, &[&["--markdown"], args].concat());
            let md = String::from_utf8_lossy(&md.stdout).into_owned();
            assert_eq!(md.contains('✅'), green, "{name}: {md}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn scan_and_plan_state_the_licence_of_the_original() {
    let dir = std::env::temp_dir().join(format!("riir-license-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let src = dir.join("repo/src");
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(dir.join("repo/.git")).unwrap();
    std::fs::write(src.join("main.py"), "print(1)\n").unwrap();
    let run = |command: &str, extra: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(["riir", command])
            .arg(&src)
            .args(extra)
            .output()
            .unwrap();
        assert!(out.status.success());
        String::from_utf8_lossy(&out.stdout).into_owned()
    };
    assert!(run("scan", &[]).contains("No licence found. A port may count as a derivative work"));
    assert!(run("scan", &["--json"]).contains("\"license\": null"));

    // Found above the scanned folder, but inside its repository.
    std::fs::write(
        dir.join("repo/COPYING"),
        "GNU GENERAL PUBLIC LICENSE\nVersion 3, 29 June 2007\n",
    )
    .unwrap();
    for command in ["scan", "plan"] {
        let out = run(command, &[]);
        assert!(
            out.contains("Original licence: GPL-3.0 (../COPYING)."),
            "{out}"
        );
    }

    std::fs::write(src.join("package.json"), "{\"license\": \"MIT\"}").unwrap();
    let out = run("plan", &[]);
    assert!(
        out.contains("Original licence: MIT (package.json)."),
        "{out}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}
