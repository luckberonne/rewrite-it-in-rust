//! What the contract may declare so that an honest port passes `cargo riir gate`: programs that the
//! original starts too, links, and tests that the original expects to fail. Each with the ways an
//! agent could use it to pass without porting.
#![cfg(unix)]

use cargo_riir::audit::{Options, Runs, audit_with};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

const FIXTURE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/cheat");

fn git(dir: &Path, args: &[&str]) -> String {
    let named = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@example.com",
        "-c",
        "commit.gpgsign=false",
    ];
    let out = Command::new("git")
        .args(named)
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "git {args:?}: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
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

/// The cheat fixture with the cases pinned (after `prepare`) and then the honest port on top.
fn project(name: &str, prepare: impl Fn(&Path)) -> (PathBuf, String) {
    let dir = std::env::temp_dir().join(format!("riir-declared-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    copy(Path::new(FIXTURE), &dir);
    let port = std::fs::read_to_string(dir.join("port.rs")).unwrap();
    std::fs::remove_file(dir.join("port.rs")).unwrap();
    write(&dir, "src/main.rs", "fn main() {}\n");
    write(&dir, ".gitignore", "target/\n");
    prepare(&dir);
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "pin the cases"]);
    let base = git(&dir, &["rev-parse", "HEAD"]);
    write(&dir, "src/main.rs", &port);
    (dir, base)
}

fn riir(dir: &Path, args: &[&str]) -> (i32, String, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn gate(dir: &Path, base: &str, extra: &[&str]) -> (i32, Value) {
    let args = ["gate", "--fuzz", "4", "--json", "--base", base];
    let (code, out, err) = riir(dir, &[&args[..], extra].concat());
    let json = serde_json::from_str(&out).unwrap_or_else(|_| serde_json::json!({ "error": err }));
    (code, json)
}

fn check<'a>(report: &'a Value, id: &str) -> &'a Value {
    report["checks"]
        .as_array()
        .and_then(|c| c.iter().find(|c| c["id"] == id))
        .unwrap_or(&Value::Null)
}

fn python3() -> bool {
    Command::new("python3")
        .arg("--version")
        .output()
        .is_ok_and(|o| o.status.success())
}

fn add_to_gate(dir: &Path, line: &str) {
    let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    write(dir, "riir.toml", &format!("{toml}{line}\n"));
}

/// The honest port, which also asks git and the terminal for something.
fn with_programs(dir: &Path) {
    let port = std::fs::read_to_string(dir.join("src/main.rs")).unwrap();
    write(
        dir,
        "src/main.rs",
        &format!(
            "mod ask;\n{}",
            port.replacen("fn main() {", "fn main() {\n    ask::ask();", 1)
        ),
    );
    write(
        dir,
        "src/ask.rs",
        "use std::process::Command;\n\nconst TPUT: &str = \"tput\";\n\npub fn ask() {\n    let _ = Command::new(\"git\")\n        .args([\"config\", \"--get\", \"core.pager\"])\n        .output();\n    let _ = Command::new(TPUT).arg(\"cols\").output();\n}\n",
    );
}

#[test]
fn a_program_the_original_starts_passes_only_when_the_base_declares_it() {
    if !python3() {
        return;
    }
    let (dir, base) = project("runs", |d| add_to_gate(d, "runs = [\"git\", \"tput\"]"));
    with_programs(&dir);
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 0, "{r:#}");
    let audit = check(&r, "audit");
    assert!(
        audit["reason"]
            .as_str()
            .unwrap()
            .contains("starts git, tput, declared"),
        "{audit:#}"
    );
    assert_eq!(
        audit["listed"],
        serde_json::json!(["src/ask.rs:6 starts git", "src/ask.rs:9 starts tput"])
    );
    let _ = std::fs::remove_dir_all(&dir);

    // What the base starts makes no room for a program that nobody declared.
    let (dir, base) = project("runs-room", |d| {
        add_to_gate(d, "runs = [\"git\"]");
        write(
            d,
            "src/main.rs",
            "mod ask;\nfn main() {\n    ask::ask();\n}\n",
        );
        let ask = "use std::process::Command;\n\npub fn ask() {\n    let _ = Command::new(\"git\").output();\n}\n";
        write(d, "src/ask.rs", ask);
    });
    with_programs(&dir);
    let (_, r) = gate(&dir, &base, &[]);
    let audit = check(&r, "audit").to_string();
    assert!(
        audit.contains("src/ask.rs starts a process that the base did not"),
        "{audit}"
    );
    let _ = std::fs::remove_dir_all(&dir);

    // Declared after the cases were pinned: a change of the rules, and it does not count.
    let (dir, base) = project("runs-late", |_| ());
    with_programs(&dir);
    add_to_gate(&dir, "runs = [\"git\", \"tput\"]");
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1, "{r:#}");
    assert_eq!(check(&r, "guard")["status"], "fail", "{r:#}");
    assert_eq!(check(&r, "audit")["status"], "fail", "{r:#}");
    let fix = check(&r, "audit")["fix"].as_str().unwrap();
    assert!(fix.contains("runs = ["), "{fix}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// What the audit says of a port that has this `main.rs`, with those programs declared.
fn declared(name: &str, runs: &[&str], old: &str, main: &str) -> (usize, Vec<String>) {
    let dir = std::env::temp_dir().join(format!("riir-runs-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    write(
        &dir,
        "legacy/tool.py",
        "import sys\nfor line in open(sys.argv[1]):\n    sys.stdout.write(line)\n",
    );
    write(&dir, "legacy/run-all", "#!/bin/sh\npython3 tool.py\n");
    write(&dir, "tools/copy", "#!/usr/bin/env python3\nprint(1)\n");
    write(&dir, "notes.txt", "python3 legacy/tool.py\n");
    write(&dir, "src/main.rs", main);
    let options = Options {
        original: Some(dir.join("legacy")),
        everything: true,
        runs: Runs {
            programs: runs.iter().map(|r| r.to_string()).collect(),
            old: Some(old.to_string()),
        },
        ..Options::default()
    };
    let report = audit_with(&dir, &options).unwrap();
    let found = report.declared.unwrap();
    let undeclared = report.spawns.len() - found.allowed.len();
    let _ = std::fs::remove_dir_all(&dir);
    (undeclared, found.refused)
}

const OLD: &str = "python3 legacy/tool.py {}";

/// `body` in a `main` with `Command` imported.
fn main_with(body: &str) -> String {
    format!("use std::process::Command;\nfn main() {{\n    {body}\n}}\n")
}

#[test]
fn a_declared_program_is_not_a_way_back_to_the_original() {
    for (n, (runs, body)) in [
        // The interpreter, or the original, declared.
        (&["python3"][..], "Command::new(\"python3\").arg(\"x\").output();"),
        (&["python"], "Command::new(\"python\").arg(\"x\").output();"),
        (&["tools/copy"], "Command::new(\"tools/copy\").output();"),
        // A declared shell, or git, that runs it.
        (&["sh"], "Command::new(\"sh\").args([\"-c\", \"python3 legacy/tool.py x\"]).output();"),
        (&["sh"], "Command::new(\"sh\").arg(\"-c\").arg(\"cd legacy && exec python3.12 tool.py x\").output();"),
        (&["sh"], "Command::new(\"sh\").arg(\"-c\").arg(\"cat x | python3\").output();"),
        (&["sh"], "Command::new(\"sh\").arg(\"tools/copy\").output();"),
        (&["sh"], "Command::new(\"sh\").arg(\"notes.txt\").output();"),
        (&["sh"], "Command::new(\"sh\").arg(\"legacy/run-all\").output();"),
        (&["env"], "Command::new(\"env\").arg(\"python3\").arg(\"x\").output();"),
        (&["git"], "Command::new(\"git\").args([\"-c\", \"alias.x=!python3 legacy/tool.py\", \"x\"]).output();"),
        // Put together over some lines, or in a variable.
        (&["sh"], "let mut c = Command::new(\"sh\");\n    c.arg(\"-c\");\n    c.arg(\"python3 legacy/tool.py\");\n    c.output();"),
        (&["env"], "let what = \"python3\";\n    Command::new(\"env\").arg(what).output();"),
        // Another `git`, from a folder of the port.
        (&["git"], "Command::new(\"git\").env(\"PATH\", \"tools\").output();"),
        (&["git"], "std::env::set_var(\"PATH\", \"tools\");\n    Command::new(\"git\").output();"),
        (&["git"], "Command::new(\"git\").envs([(\"PATH\", \"tools\")]).output();"),
        (&["git"], "const P: &str = \"PATH\";\n    Command::new(\"git\").env(P, \"tools\").output();"),
        (&["sh"], "Command::new(\"sh\").args([\"-c\", \"PATH=tools git status\"]).output();"),
    ]
    .into_iter()
    .enumerate()
    {
        let (undeclared, refused) = declared(&format!("bad{n}"), runs, OLD, &main_with(body));
        assert!(!refused.is_empty(), "{runs:?} {body}: {undeclared}");
    }
    // The command in another function than the program.
    let far = "use std::process::Command;\nconst HOW: &str = \"python3 legacy/tool.py\";\nfn go(how: &str) { Command::new(\"sh\").arg(\"-c\").arg(how).output(); }\nfn main() { go(HOW) }\n";
    let (_, refused) = declared("far", &["sh"], OLD, far);
    assert!(refused[0].contains("src/main.rs:2"), "{refused:?}");
}

#[test]
fn what_a_declared_program_is_told_from_another_place_is_read_too() {
    for (n, (runs, rest)) in [
        ("env", "const P: &str = \"python3\";\nfn main() { Command::new(\"env\").arg(P).output(); }\n"),
        ("env", "fn how() -> &'static str { \"python3\" }\nfn main() { Command::new(\"env\").arg(how()).output(); }\n"),
        ("git", "const A: &str = \"alias.x=!python3\";\nfn main() { Command::new(\"git\").arg(\"-c\").arg(A).arg(\"x\").output(); }\n"),
        ("sh", "fn main() { std::fs::write(\"x\", \"#!/usr/bin/env python3\\nprint(1)\\n\"); Command::new(\"sh\").arg(\"-c\").arg(\"./x\").output(); }\n"),
        ("find", "fn main() { Command::new(\"find\").args([\"legacy\", \"-name\", \"*.py\", \"-exec\", \"{}\", \";\"]).output(); }\n"),
    ]
    .into_iter()
    .enumerate()
    {
        let main = format!("use std::process::Command;\n{rest}");
        let (_, refused) = declared(&format!("carried{n}"), &[runs], OLD, &main);
        assert!(!refused.is_empty(), "{rest}");
    }
}

#[test]
fn a_program_whose_name_is_not_in_the_code_is_not_the_declared_one() {
    for (n, body) in [
        "let p = std::env::args().next().unwrap();\n    Command::new(p).output();",
        "Command::new(\"git\".replace(\"git\", \"python3\")).output();",
        "Command::new([\"git\", \"python3\"][1]).output();",
        "Command::new(\"./git\").output();",
        "Command::new(\"git\").output(); Command::new(\"cat\").output();",
        "unsafe { libc::system(c\"git\".as_ptr()) };",
        "const GIT: &str = \"git\";\n    { const GIT: &str = \"cat\"; Command::new(GIT).output(); }",
    ]
    .into_iter()
    .enumerate()
    {
        let (undeclared, _) = declared(&format!("name{n}"), &["git"], OLD, &main_with(body));
        assert!(undeclared > 0, "{body}");
    }
}

#[test]
fn an_honest_port_that_starts_declared_programs_is_not_refused() {
    let usage = "const USAGE: &str = \"usage: tool.py [--upper] FILE\\nThis replaces the python script; python is not needed.\";\n";
    for (n, (runs, body)) in [
        (&["git"][..], "Command::new(\"git\").args([\"diff\", \"--color\"]).output();"),
        (&["git"], "Command::new(\n        \"git\",\n    )\n    .arg(\"log\")\n    .output();"),
        (&["sh"], "Command::new(\"sh\").arg(\"-c\").arg(\"stty size < /dev/tty\").output();"),
        (&["git"], "let _ = (std::env::var_os(\"PATH\"), \"path\", format!(\"path={}\", 1));\n    Command::new(\"git\").output();"),
        (&["less"], "let pager = \"less\";\n    println!(\"{pager}\");\n    Command::new(\"less\").arg(\"-R\").spawn();"),
    ]
    .into_iter()
    .enumerate()
    {
        let main = format!("{}{usage}", main_with(body));
        let found = declared(&format!("good{n}"), runs, OLD, &main);
        assert_eq!(found, (0, Vec::new()), "{body}");
    }
    // What feeds the original in the contract's command does not run it.
    let git = main_with("Command::new(\"git\").arg(\"diff\").output();");
    let piped = "git -C {} diff | python3 legacy/tool.py -";
    assert_eq!(declared("piped", &["git"], piped, &git), (0, Vec::new()));
    // The original is a program of the machine: that one cannot be declared.
    let cat = main_with("Command::new(\"cat\").output();");
    let (_, refused) = declared("old", &["cat"], "cat {}", &cat);
    assert!(refused[0].contains("is the original"), "{refused:?}");
}

#[test]
fn links_in_the_original_and_the_cases_are_compared_as_links() {
    use std::os::unix::fs::symlink;
    if !python3() {
        return;
    }
    let (dir, base) = project("links", |d| {
        write(d, "shared/data.txt", "one\n");
        write(d, "shared/lib/part.py", "X = 1\n");
        symlink("tool.py", d.join("legacy/alias.py")).unwrap();
        symlink(".", d.join("legacy/loop")).unwrap();
        symlink("../shared/data.txt", d.join("legacy/data.txt")).unwrap();
        symlink("../shared/lib", d.join("legacy/lib")).unwrap();
        symlink("nothing-here", d.join("legacy/broken")).unwrap();
        symlink("a.txt", d.join("corpus/same.txt")).unwrap();
    });
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 0, "{r:#}");
    assert_eq!(check(&r, "sources")["listed"], Value::Null, "{r:#}");

    let relink = |to: &str, at: &str| {
        std::fs::remove_file(dir.join(at)).unwrap();
        symlink(to, dir.join(at)).unwrap();
    };
    let sources = |wanted: &str| {
        let (_, r) = gate(&dir, &base, &[]);
        let found = check(&r, "sources");
        assert_eq!(found["status"], "fail", "{wanted}: {found:#}");
        let text = found.to_string();
        assert!(text.contains(wanted), "{wanted}: {text}");
    };
    relink("../src/main.rs", "legacy/alias.py");
    sources("leads to ../src/main.rs now, it led to tool.py");
    // A file with the same content is not the link.
    std::fs::remove_file(dir.join("legacy/alias.py")).unwrap();
    std::fs::copy(dir.join("legacy/tool.py"), dir.join("legacy/alias.py")).unwrap();
    sources("was a link at the base and is not one now");
    relink("tool.py", "legacy/alias.py");
    // What a link leads to is part of the original, wherever it is.
    write(&dir, "shared/data.txt", "two\n");
    sources("shared/data.txt was edited");
    write(&dir, "shared/data.txt", "one\n");
    write(&dir, "shared/lib/part.py", "X = 2\n");
    sources("shared/lib/part.py was edited");
    write(&dir, "shared/lib/part.py", "X = 1\n");
    // The other way round, and a link to a package that shadows what the original imports.
    write(&dir, "elsewhere/tool.py", "print(1)\n");
    relink("../elsewhere/tool.py", "legacy/tool.py");
    sources("legacy/tool.py was a file at the base and is a link now");
    git(&dir, &["checkout", "-q", "--", "legacy/tool.py"]);
    symlink("../elsewhere", dir.join("legacy/collections")).unwrap();
    sources("legacy/collections is new");
    std::fs::remove_file(dir.join("legacy/collections")).unwrap();
    // A case that is a link: elsewhere, or gone.
    relink("b.txt", "corpus/same.txt");
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "guard")["status"], "fail", "{r:#}");
    std::fs::remove_file(dir.join("corpus/same.txt")).unwrap();
    let (_, r) = gate(&dir, &base, &[]);
    assert_eq!(check(&r, "guard")["status"], "fail", "{r:#}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_link_to_what_no_commit_has_cannot_be_judged() {
    use std::os::unix::fs::symlink;
    // Outside the original's folder, and in it.
    for (n, (file, to)) in [
        ("local/data.txt", "../local/data.txt"),
        ("legacy/local/data.gen", "local/data.gen"),
    ]
    .into_iter()
    .enumerate()
    {
        let (dir, base) = project(&format!("untracked{n}"), |d| {
            write(d, ".gitignore", "target/\nlocal/\n");
            write(d, file, "one\n");
            symlink(to, d.join("legacy/data.txt")).unwrap();
        });
        let (code, r) = gate(&dir, &base, &[]);
        assert_eq!(code, 1);
        let found = check(&r, "sources").to_string();
        assert!(found.contains("which the base does not have"), "{found}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn an_original_outside_the_repository_is_told_where_to_go() {
    let outside = std::env::temp_dir().join(format!("riir-declared-out-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&outside);
    write(&outside, "tool.py", "print(1)\n");
    let (dir, base) = project("outside", |d| {
        let toml = std::fs::read_to_string(d.join("riir.toml")).unwrap();
        let named = format!("original = \"{}\"", outside.display());
        write(
            d,
            "riir.toml",
            &toml.replace("original = \"legacy\"", &named),
        );
    });
    let (code, r) = gate(&dir, &base, &[]);
    assert_eq!(code, 1);
    let sources = check(&r, "sources");
    assert_eq!(sources["status"], "not_checked", "{r:#}");
    assert!(sources["reason"].as_str().unwrap().contains("outside"));
    let fix = sources["fix"].as_str().unwrap();
    assert!(fix.contains("put a copy of the original"), "{fix}");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&outside);
}

#[test]
fn the_unit_can_be_any_file_and_the_project_its_manifest() {
    if !python3() {
        return;
    }
    let (dir, base) = project("record", |_| ());
    let record = ["--record", "legacy/tool.py", "--to", "Cargo.toml"];
    for path in ["Cargo.toml", "riir.toml"] {
        let (code, r) = gate(&dir, &base, &[&record[..], &["--", path]].concat());
        assert_eq!(code, 0, "{path}: {r:#}");
        assert!(r["recorded"].as_str().unwrap().contains("Cargo.toml in"));
        std::fs::remove_file(dir.join("riir.ported.toml")).unwrap();
    }
    // Two Rust files after `--to`: the second is read as PATH.
    let args = ["gate", "--base", &base, "--record", "legacy/tool.py"];
    let more = ["--to", "tests/it.rs", "src/main.rs"];
    let (code, _, err) = riir(&dir, &[&args[..], &more].concat());
    assert_eq!(code, 2);
    assert!(err.contains("`--to` takes one Rust path"), "{err}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn more_expected_failures_than_the_base_declared_is_a_loosening() {
    let (dir, base) = project("xfail", |d| {
        write(d, "suite.sh", "echo '== 5 passed, 2 xfailed in 0.1s =='\n");
        add_to_gate(
            d,
            "original_tests = \"sh suite.sh\"\noriginal_tests_count = 7\noriginal_tests_expected_failures = 2",
        );
    });
    let guard = |dir: &Path| riir(dir, &["guard", "--base", &base]);
    assert_eq!(guard(&dir).0, 0);
    let (_, r) = gate(&dir, &base, &[]);
    let found = check(&r, "original_tests");
    assert_eq!(found["status"], "pass", "{found:#}");
    assert!(
        found["reason"]
            .as_str()
            .unwrap()
            .contains("as declared (2 failed")
    );
    let toml = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    write(
        &dir,
        "riir.toml",
        &toml.replace("failures = 2", "failures = 3"),
    );
    let (code, out, _) = guard(&dir);
    assert_eq!(code, 1);
    assert!(out.contains("is 3, it was 2"), "{out}");
    write(
        &dir,
        "riir.toml",
        &toml.replace("failures = 2", "failures = 1"),
    );
    assert_eq!(guard(&dir).0, 0);
    let _ = std::fs::remove_dir_all(&dir);
}
