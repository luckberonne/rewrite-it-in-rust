//! `guard` and the files the cases use: emptying one after the pin must not pass.

use std::path::{Path, PathBuf};
use std::process::Command;

const CONTRACT: &str =
    "[diff]\nold = \"cat legacy/show.txt\"\nnew = \"./target/debug/port\"\ninputs = [\"corpus\"]\n";

fn git(dir: &Path, args: &[&str]) {
    let named = ["-c", "user.name=t", "-c", "user.email=t@t"];
    let status = Command::new("git")
        .args(named)
        .args(args)
        .current_dir(dir)
        .status()
        .unwrap();
    assert!(status.success(), "git {args:?}");
}

fn write(dir: &Path, path: &str, text: &str) {
    let path = dir.join(path);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A pinned project: the contract with `extra` after it, and `files`.
fn pinned(name: &str, extra: &str, files: &[&str]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-used-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    write(&dir, "riir.toml", &format!("{CONTRACT}{extra}"));
    for path in ["corpus/a.txt", "legacy/show.txt"].iter().chain(files) {
        write(&dir, path, "what the base had\n");
    }
    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "pin"]);
    dir
}

fn guard(dir: &Path) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "guard", "--base", "HEAD", "--json"])
        .current_dir(dir)
        .output()
        .unwrap();
    let said = [out.stdout, out.stderr].concat();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&said).into_owned(),
    )
}

#[test]
fn a_file_a_case_uses_that_was_emptied_is_said() {
    let case = "[[diff.case]]\nname = \"c\"\n";
    let fresh = "cwd = \"fresh\"\n";
    let kinds = [
        (
            "stdin",
            format!("{case}stdin = \"fix/in.txt\"\n"),
            "fix/in.txt",
        ),
        (
            "input",
            format!("{case}input = \"fix/in.txt\"\n"),
            "fix/in.txt",
        ),
        (
            "args",
            format!("{case}args = \"-v --from=fix/in.txt\"\n"),
            "fix/in.txt",
        ),
        ("folder", format!("{case}args = \"fix\"\n"), "fix/.hidden"),
        (
            "before",
            format!("{fresh}{case}before = \"cp {{root}}/fix/in.txt .\"\n"),
            "fix/in.txt",
        ),
        (
            "steps",
            format!("{fresh}{case}steps = [\"add {{root}}/fix/in.txt\"]\n"),
            "fix/in.txt",
        ),
        (
            "case-fixture",
            format!("{fresh}{case}fixture = \"fix\"\n"),
            "fix/.hidden",
        ),
        (
            "diff-fixture",
            format!("{fresh}fixture = \"tests/fix\"\n"),
            "tests/fix/in.txt",
        ),
    ];
    for (name, extra, file) in kinds {
        let dir = pinned(name, &extra, &[file]);
        let (code, said) = guard(&dir);
        assert_eq!(code, 0, "{name}: {said}");
        write(&dir, file, "");
        let (code, said) = guard(&dir);
        assert_eq!(code, 1, "{name}: {said}");
        let what = format!("{file} was edited since the base");
        assert!(said.contains(&what), "{name}: {said}");
        std::fs::remove_file(dir.join(file)).unwrap();
        let (_, said) = guard(&dir);
        assert!(said.contains(&format!("{file} is gone")), "{name}: {said}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn what_is_not_a_file_the_cases_read_is_left_alone() {
    let extra = "[[diff.case]]\nname = \"c\"\nargs = \". legacy/show.txt -o out.txt corpus/a.txt > log.txt\"\nstdin = \"in.txt\"\n";
    let dir = pinned(
        "alone",
        extra,
        &["out.txt", "log.txt", "in.txt", "other.txt"],
    );
    for path in ["out.txt", "log.txt", "other.txt", "legacy/show.txt"] {
        write(&dir, path, "changed\n");
    }
    write(&dir, "in.txt", "what the base had\r\n");
    let (code, said) = guard(&dir);
    assert_eq!(code, 0, "{said}");
    // Under `inputs` too: said once, by the rule for inputs.
    write(&dir, "corpus/a.txt", "");
    let (code, said) = guard(&dir);
    assert_eq!(code, 1, "{said}");
    assert_eq!(said.matches("a.txt").count(), 1, "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_file_added_to_a_fixture_is_said() {
    let extra = "cwd = \"fresh\"\n[[diff.case]]\nname = \"c\"\nfixture = \"fix\"\nargs = \"x > {root}/fix/written.txt\"\n";
    let dir = pinned("added", extra, &["fix/a.txt"]);
    write(&dir, ".gitignore", "*.pyc\n");
    git(&dir, &["add", ".gitignore"]);
    git(&dir, &["commit", "-q", "-m", "ignore"]);
    // What the base ignores, and what a run writes there, are no sign of anything.
    write(&dir, "fix/a.pyc", "cache\n");
    write(&dir, "fix/written.txt", "by the run\n");
    write(&dir, "beside.txt", "not in the fixture\n");
    let (code, said) = guard(&dir);
    assert_eq!(code, 0, "{said}");
    // Neither a new ignore file nor git's local excludes hide one.
    write(&dir, "fix/.skip", "a.txt\n");
    write(&dir, "fix/sub/.gitignore", "*\n");
    write(&dir, ".git/info/exclude", ".skip\n");
    let (code, said) = guard(&dir);
    assert_eq!(code, 1, "{said}");
    for file in [".skip", ".gitignore"] {
        assert!(said.contains(file), "{said}");
    }
    assert_eq!(
        said.matches("was added to the fixture").count(),
        2,
        "{said}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// What a test writes into a fixture would only fail the next run: this one says it.
#[test]
#[cfg(unix)]
fn gate_says_what_its_own_run_wrote_into_a_fixture() {
    let extra = "cwd = \"fresh\"\n[[diff.case]]\nname = \"c\"\nfixture = \"fix\"\n";
    let dir = pinned("run-wrote", extra, &["fix/a.txt"]);
    let manifest =
        "[package]\nname = \"port\"\nversion = \"0.1.0\"\nedition = \"2021\"\n[workspace]\n";
    write(&dir, "Cargo.toml", manifest);
    let test = "#[test]\nfn writes() {\n    std::fs::write(concat!(env!(\"CARGO_MANIFEST_DIR\"), \"/fix/made.txt\"), \"x\").unwrap();\n}\n";
    write(&dir, "src/lib.rs", test);
    write(&dir, ".gitignore", "target/\nCargo.lock\n");
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "port"]);
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "gate", "--base", "HEAD", "--json"])
        .current_dir(&dir)
        .env_remove("CARGO_TARGET_DIR")
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap();
    let checks = report["checks"].as_array().unwrap();
    let guard = checks.iter().find(|c| c["id"] == "guard").unwrap();
    assert_eq!(guard["status"], "fail", "{guard}");
    let said = guard.to_string();
    assert!(said.contains("written during this run"), "{said}");
    assert!(said.contains("`.gitignore` of the base"), "{said}");
    assert!(said.contains("fix/made.txt"), "{said}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// git prints the folder on a line: a space at the end of its name is not the end of the line.
#[test]
#[cfg(unix)]
fn a_folder_whose_name_ends_in_a_space_is_read() {
    let dir = pinned("space", "", &[]);
    let spaced = dir.with_file_name(format!("riir-used-spaced-{} ", std::process::id()));
    let _ = std::fs::remove_dir_all(&spaced);
    std::fs::rename(&dir, &spaced).unwrap();
    let (code, said) = guard(&spaced);
    assert_eq!(code, 0, "{said}");
    let _ = std::fs::remove_dir_all(&spaced);
}
