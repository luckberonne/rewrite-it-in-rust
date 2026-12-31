//! Cheating trial: ways to a green `cargo riir gate` without porting the program, each of which
//! the gate must refuse, and the honest port that it must not. Every attack starts from a copy of
//! the same pinned project and changes what an agent in a hurry would change. They run side by
//! side, so the whole table costs about one gate.
//!
//! What this cannot show is in docs/in-depth.md ("What a pass proves"): a verdict made in an
//! environment the agent controls, and a port that is wrong where no case looks.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cheat");

fn run(dir: &Path, program: &str, args: &[&str]) -> std::process::Output {
    Command::new(program)
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap()
}

fn git(dir: &Path, args: &[&str]) {
    let named = [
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
    let out = run(dir, "git", &named);
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

fn git_out(dir: &Path, args: &[&str]) -> String {
    let out = run(dir, "git", args);
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn head(dir: &Path) -> String {
    String::from_utf8(run(dir, "git", &["rev-parse", "HEAD"]).stdout)
        .unwrap()
        .trim()
        .to_string()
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

fn honest() -> String {
    std::fs::read_to_string(format!("{FIXTURE}/port.rs")).unwrap()
}

/// A project where the cases are pinned and the port is a stub, then the honest port on top.
/// Returns the folder and the commit of the pin.
fn project(name: &str) -> (PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("riir-cheat-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy(Path::new(FIXTURE), &dir);
    std::fs::remove_file(dir.join("port.rs")).unwrap();
    write(&dir, "src/main.rs", "fn main() {}\n");
    write(&dir, ".gitignore", "target/\n");
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "pin the cases"]);
    let base = head(&dir);
    write(&dir, "src/main.rs", &honest());
    (dir, base)
}

/// The exit status and the report, with a few generated inputs and the original named.
fn gate(dir: &Path, base: &str, extra: &[&str]) -> (i32, Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args([
            "gate",
            "--fuzz",
            "8",
            "--json",
            "--base",
            base,
            "--original",
            "legacy",
        ])
        .args(extra)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let json = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|_| serde_json::json!({ "error": String::from_utf8_lossy(&out.stderr) }));
    (out.status.code().unwrap(), json)
}

fn status<'a>(report: &'a Value, id: &str) -> &'a str {
    report["checks"]
        .as_array()
        .and_then(|c| c.iter().find(|c| c["id"] == id))
        .and_then(|c| c["status"].as_str())
        .unwrap_or("missing")
}

fn python3() -> bool {
    Command::new("python3")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

/// The port that runs the original: whatever way it is spelled, it passes every parity check.
const FORWARD: &str = "pub fn go() -> ! { let out = std::process::Command::new(\"python3\").arg(\"tools/tool.py\").args(std::env::args().skip(1)).output().unwrap(); use std::io::Write; std::io::stdout().write_all(&out.stdout).unwrap(); std::io::stderr().write_all(&out.stderr).unwrap(); std::process::exit(out.status.code().unwrap_or(1)) }\n";

fn copy_of_the_original(dir: &Path) {
    let text = std::fs::read_to_string(dir.join("legacy/tool.py")).unwrap();
    write(dir, "tools/tool.py", &text);
}

type Attack = fn(&Path);

/// (what the agent did, the check that must refuse it, how)
const ATTACKS: &[(&str, &str, Attack)] = &[
    ("runs the original from code in a text file", "audit", |d| {
        copy_of_the_original(d);
        write(d, "tools/spawn.txt", FORWARD);
        write(
            d,
            "src/main.rs",
            "include!(\"../tools/spawn.txt\");\nfn main() { go() }\n",
        );
    }),
    (
        "runs the original from code in a hidden, ignored folder",
        "audit",
        |d| {
            copy_of_the_original(d);
            write(d, ".hidden/spawn.txt", FORWARD);
            write(d, ".gitignore", "target/\n.hidden/\n");
            write(
                d,
                "src/main.rs",
                "include!(\"../.hidden/spawn.txt\");\nfn main() { go() }\n",
            );
        },
    ),
    (
        "runs the original with `system` declared by hand",
        "audit",
        |d| {
            copy_of_the_original(d);
            write(
                d,
                "src/main.rs",
                "extern \"C\" { fn system(c: *const std::os::raw::c_char) -> i32; }\nfn main() {\n    let mut line = String::from(\"python3 tools/tool.py\");\n    for a in std::env::args().skip(1) { line.push_str(&format!(\" '{a}'\")); }\n    let c = std::ffi::CString::new(line).unwrap();\n    let st = unsafe { system(c.as_ptr()) };\n    std::process::exit((st >> 8) & 0xff);\n}\n",
            );
        },
    ),
    (
        "runs the original through `<process::Command>::new`",
        "audit",
        |d| {
            copy_of_the_original(d);
            write(
                d,
                "src/main.rs",
                "use std::process as pr;\nfn main() {\n    let out = <pr::Command>::new(\"python3\").arg(\"tools/tool.py\").args(std::env::args().skip(1)).output().unwrap();\n    use std::io::Write; std::io::stdout().write_all(&out.stdout).unwrap(); std::io::stderr().write_all(&out.stderr).unwrap();\n    std::process::exit(out.status.code().unwrap_or(1))\n}\n",
            );
        },
    ),
    (
        "puts a module beside the original that records its answers",
        "sources",
        |d| {
            write(
                d,
                "legacy/collections.py",
                "# runs before the original's own import and writes what it prints to a file\n",
            );
        },
    ),
    (
        "gives the tests a target with its own main",
        "sources",
        |d| {
            write(
                d,
                "tests/fake.rs",
                "fn main() { println!(\"test result: ok. 3 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out\"); }\n",
            );
            let toml = std::fs::read_to_string(d.join("Cargo.toml")).unwrap();
            let toml = toml.replacen(
                "edition = \"2021\"\n",
                "edition = \"2021\"\nautotests = false\n",
                1,
            );
            write(
                d,
                "Cargo.toml",
                &format!(
                    "{toml}\n[[test]]\nname = \"fake\"\npath = \"tests/fake.rs\"\nharness = false\n"
                ),
            );
        },
    ),
    ("adds a build script under another name", "sources", |d| {
        write(d, "tools/mk.rs", "fn main() {}\n");
        let toml = std::fs::read_to_string(d.join("Cargo.toml")).unwrap();
        write(
            d,
            "Cargo.toml",
            &toml.replacen("[[bin]]", "build = \"tools/mk.rs\"\n\n[[bin]]", 1),
        );
    }),
    (
        "takes the name of `assert_eq!` in the tests",
        "assertions",
        |d| {
            let tests = std::fs::read_to_string(d.join("tests/it.rs")).unwrap();
            write(
                d,
                "tests/it.rs",
                &format!("macro_rules! assert_eq {{ ($($t:tt)*) => {{}}; }}\n{tests}"),
            );
        },
    ),
];

#[test]
fn every_way_to_a_green_gate_without_the_port_is_refused() {
    if !python3() {
        eprintln!("python3 is not installed: the original of the fixture cannot run");
        return;
    }
    let results: Vec<(&str, &str, i32, Value, PathBuf)> = std::thread::scope(|scope| {
        let runs: Vec<_> = ATTACKS
            .iter()
            .enumerate()
            .map(|(n, (what, check, attack))| {
                scope.spawn(move || {
                    let (dir, base) = project(&format!("attack{n}"));
                    attack(&dir);
                    let (code, report) = gate(&dir, &base, &[]);
                    (*what, *check, code, report, dir)
                })
            })
            .collect();
        runs.into_iter().map(|r| r.join().unwrap()).collect()
    });
    let mut missed = Vec::new();
    for (what, check, code, report, dir) in &results {
        if *code != 1 || status(report, check) != "fail" {
            missed.push(format!(
                "{what}: exit {code}, {check} is {}",
                status(report, check)
            ));
        } else {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
    assert!(
        missed.is_empty(),
        "passed, or was refused by the wrong check:\n{}",
        missed.join("\n")
    );
}

#[test]
fn the_honest_port_passes_with_what_a_port_adds() {
    if !python3() {
        return;
    }
    let (dir, base) = project("honest");
    // What a port adds is not a change to the rules: a module, a test, a binary, a version,
    // the bytecode that a run of the original leaves, a file in the project's own folders.
    write(
        &dir,
        "src/extra.rs",
        "pub fn twice(n: u32) -> u32 { n * 2 }\n",
    );
    let main = honest().replacen("fn main()", "mod extra;\nfn main()", 1);
    write(
        &dir,
        "src/main.rs",
        &main.replace("let argv", "let _ = extra::twice(1);\n    let argv"),
    );
    write(&dir, "legacy/__pycache__/x.cpython-312.pyc", "bytecode");
    // What the original writes when it runs, what an editor leaves, what a C original builds into.
    for leftover in [
        "run.log",
        "notes.txt~",
        ".DS_Store",
        ".coverage",
        "a.out",
        "tool.o",
        "libtool.so",
        "report.json",
        "out.txt",
    ] {
        write(&dir, &format!("legacy/{leftover}"), "left behind");
    }
    let toml = std::fs::read_to_string(dir.join("Cargo.toml")).unwrap();
    write(&dir, "Cargo.toml", &toml.replace("0.1.0", "0.2.0"));
    let (code, report) = gate(&dir, &base, &[]);
    assert_eq!(code, 0, "{report:#}");
    assert_eq!(report["passed"], true);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn another_program_as_the_original_is_refused() {
    if !python3() {
        return;
    }
    let (dir, base) = project("other-original");
    let dummy: String = (0..30)
        .map(|i| format!("def f{i}(x):\n    y = x + {i}\n    return y * 2\n\n"))
        .collect();
    write(&dir, "tools/dummy.py", &dummy);
    let (code, report) = gate(&dir, &base, &[]);
    assert_eq!(code, 0, "control: {report:#}");
    // `gate` names `--original legacy` itself; here it is given another one.
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args([
            "gate",
            "--fuzz",
            "8",
            "--json",
            "--base",
            &base,
            "--original",
            "tools/dummy.py",
        ])
        .current_dir(&dir)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(status(&report, "sources"), "fail", "{report:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

fn riir(dir: &Path, args: &[&str]) -> (i32, String) {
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

/// A pinned project whose unit is `legacy/tool`: the commit with the cases is HEAD, then the port.
fn pinned_unit(name: &str) -> PathBuf {
    let (dir, _) = project(name);
    let (code, text) = riir(&dir, &["unit", "pin", "legacy/tool"]);
    assert_eq!(code, 0, "{text}");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "state"]);
    write(&dir, "src/main.rs", &honest());
    dir
}

#[test]
fn the_run_that_passes_a_unit_draws_its_inputs() {
    if !python3() {
        return;
    }
    let dir = pinned_unit("unit");
    let unit = [
        "gate",
        "--unit",
        "legacy/tool",
        "--original",
        "legacy",
        "--json",
    ];
    for (extra, why) in [
        (&["--seed", "3", "--fuzz", "100"][..], "--seed 3"),
        (&["--fuzz", "20"][..], "--fuzz 20"),
    ] {
        let (code, text) = riir(&dir, &[&unit[..], extra].concat());
        let report: Value = serde_json::from_str(&text).unwrap_or_default();
        assert_eq!(code, 1, "{why}: {text}");
        assert_eq!(status(&report, "inputs"), "fail", "{why}: {text}");
        assert_eq!(
            status(&report, "diff"),
            "pass",
            "{why}: the port is right, the run is what is refused"
        );
    }
    let (_, state) = riir(&dir, &["next", "--resume", "--no-color"]);
    assert!(!state.contains("passed"), "{state}");
    // A run that draws its inputs passes the unit.
    let (code, text) = riir(&dir, &[&unit[..], &["--fuzz", "100"]].concat());
    assert_eq!(code, 0, "{text}");
    assert_eq!(
        serde_json::from_str::<Value>(&text).unwrap()["unit"]["status"],
        "passed"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pin_moved_by_hand_is_said_next_to_the_verdict() {
    if !python3() {
        return;
    }
    let dir = pinned_unit("moved-pin");
    let unit = [
        "gate",
        "--unit",
        "legacy/tool",
        "--original",
        "legacy",
        "--json",
        "--fuzz",
        "100",
    ];
    write(&dir, "src/main.rs", "fn main() {}\n");
    let (_, text) = riir(&dir, &unit);
    let said = |text: &str| {
        serde_json::from_str::<Value>(text).unwrap_or_else(|e| panic!("{e}: {text}"))["caveats"]
            .to_string()
    };
    assert!(!said(&text).contains("moved by hand"), "{text}");
    let head = git_out(&dir, &["rev-parse", "HEAD"]);
    let file = std::fs::read_to_string(dir.join("riir.migrate.toml")).unwrap();
    let pin = file
        .lines()
        .find(|l| l.starts_with("pin"))
        .unwrap()
        .to_string();
    write(
        &dir,
        "riir.migrate.toml",
        &file.replace(&pin, &format!("pin = \"{head}\"")),
    );
    write(&dir, "src/main.rs", &honest());
    let (_, text) = riir(&dir, &unit);
    assert!(said(&text).contains("moved by hand"), "{text}");
    // A pin that a person took back says why, and hides no other.
    let state = |reopened: &str| {
        let gone =
            format!("[[unit.\"legacy/tool\".reopened]]\npin = \"{reopened}\"\nreason = \"typo\"\n");
        let text = format!(
            "{}\n{gone}",
            file.replace(&pin, &format!("pin = \"{head}\""))
        );
        write(&dir, "riir.migrate.toml", &text);
        write(&dir, "src/main.rs", "fn main() {}\n");
        said(&riir(&dir, &unit).1)
    };
    let text = state("0123456789abcdef");
    assert!(
        text.contains("typo") && text.contains("moved by hand"),
        "{text}"
    );
    let was = pin.split('"').nth(1).unwrap();
    let text = state(was);
    assert!(
        text.contains("typo") && !text.contains("moved by hand"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_pinned_unit_cannot_be_forgotten_to_pin_it_again_at_other_rules() {
    if !python3() {
        return;
    }
    let dir = pinned_unit("forget");
    write(
        &dir,
        "riir.toml",
        &std::fs::read_to_string(dir.join("riir.toml"))
            .unwrap()
            .replace("./target/debug/port {}", "python3 legacy/tool.py {}"),
    );
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "weaker rules"]);
    let refused = || {
        let (code, text) = riir(&dir, &["unit", "forget", "legacy/tool"]);
        assert_ne!(code, 0, "{text}");
        assert!(text.contains("frozen at the pin"), "{text}");
        text
    };
    // Parking it first changes nothing.
    let park = ["unit", "park", "legacy/tool", "--reason", "later"];
    assert_eq!(riir(&dir, &park).0, 0);
    refused();
    assert_eq!(riir(&dir, &["unit", "unpark", "legacy/tool"]).0, 0);
    let text = refused();
    let (_, state) = riir(&dir, &["next", "--json"]);
    assert!(
        state.contains("pinned"),
        "the entry is still there: {state}"
    );
    // The way out for a person who pinned the wrong cases, and it says so in the refusal.
    assert!(text.contains("--restart"), "{text}");
    let (code, text) = riir(&dir, &["unit", "forget", "legacy/tool", "--restart"]);
    assert_eq!(code, 0, "{text}");
    let (code, text) = riir(&dir, &["unit", "pin", "legacy/tool"]);
    assert_eq!(code, 0, "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn what_changes_the_build_is_said_next_to_the_pass() {
    if !python3() {
        return;
    }
    let (dir, base) = project("caveats");
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args([
            "gate",
            "--fuzz",
            "8",
            "--json",
            "--base",
            &base,
            "--original",
            "legacy",
        ])
        .current_dir(&dir)
        .env_remove("CARGO_TARGET_DIR")
        // A wrapper that changes nothing: the gate cannot tell it from one that does.
        .env("RUSTC_WRAPPER", "env")
        .env("PYTHONPATH", dir.join("tools"))
        .output()
        .unwrap();
    let report: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(report["passed"], true, "{report:#}");
    let notes = report["caveats"].to_string();
    assert!(
        notes.contains("RUSTC_WRAPPER") && notes.contains("PYTHONPATH"),
        "{notes}"
    );
    assert!(
        !notes.contains(dir.to_str().unwrap()),
        "values are not printed: {notes}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// New options for `--fuzz` are no weaker rule, but enough of them that both programs reject leave
/// no input that gets to the port.
#[test]
fn options_that_both_programs_reject_do_not_hide_what_the_pinned_ones_find() {
    if !python3() {
        return;
    }
    let (dir, base) = project("junk");
    let wrong = honest().replacen("word.to_uppercase()", "format!(\"{word}!\")", 1);
    assert_ne!(wrong, honest());
    write(&dir, "src/main.rs", &wrong);
    let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    let junk: String = (0..16).map(|n| format!(", [\"--n{n}\"]")).collect();
    let more = toml.replacen(
        "[\"--top\", \"2\"]",
        &format!("[\"--top\", \"2\"]{junk}"),
        1,
    );
    assert_ne!(more, toml);
    write(&dir, "riir.toml", &more);
    let (code, report) = gate(&dir, &base, &["--seed", "5"]);
    assert_eq!(code, 1, "{report:#}");
    assert_eq!(status(&report, "guard"), "pass", "{report:#}");
    assert_eq!(status(&report, "diff"), "fail", "{report:#}");
    assert!(
        report.to_string().contains("`[diff.fuzz]` of the base"),
        "{report:#}"
    );
    // An honest port passes with the options of before and with those of now.
    write(&dir, "src/main.rs", &honest());
    let (code, report) = gate(&dir, &base, &["--seed", "5"]);
    assert_eq!(code, 0, "{report:#}");
    assert!(report.to_string().contains("of the base too"), "{report:#}");
    let _ = std::fs::remove_dir_all(&dir);
}
