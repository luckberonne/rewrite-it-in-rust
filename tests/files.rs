//! End to end: comparing the files the programs write, from a riir.toml.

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

fn json(dir: &Path, args: &[&str]) -> serde_json::Value {
    let out = riir(dir, &[&["diff", "--json"], args].concat());
    serde_json::from_slice(&out.stdout).unwrap_or_else(|e| panic!("{e}: {}", text(&out)))
}

fn project(name: &str, contract: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-e2e-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.csv"), "id,qty\n1,5\n").unwrap();
    std::fs::write(dir.join("corpus/b.csv"), "id,qty\n1,0\n").unwrap();
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    dir
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name != ".riir")
        .collect();
    names.sort();
    names
}

/// The port prints the right thing and writes the wrong file for one of the inputs.
#[cfg(unix)]
const CONVERTER: &str = r#"[diff]
old = "cat {} > out.json; echo done"
new = "sed s/,0/,/ {} > out.json; echo done"
inputs = ["corpus"]
runs = 2
"#;

#[cfg(unix)]
#[test]
fn one_more_line_compares_the_file_a_converter_writes() {
    let dir = project("converter", CONVERTER);
    let out = riir(&dir, &["diff"]);
    assert!(out.status.success(), "{}", text(&out));
    let shown = text(&out);
    assert!(shown.contains("Not compared: `out.json`"), "{shown}");
    assert!(!shown.contains("Parity holds"), "{shown}");

    // The line that the report asks for.
    let line = "files = { compare = [\"out.json\"] }";
    assert!(shown.contains(line), "{shown}");
    std::fs::write(dir.join("riir.toml"), format!("{CONVERTER}{line}\n")).unwrap();
    let out = riir(&dir, &["diff"]);
    assert_eq!(out.status.code(), Some(2), "{}", text(&out));
    assert!(text(&out).contains("already there"), "{}", text(&out));

    std::fs::remove_file(dir.join("out.json")).unwrap();
    let out = riir(&dir, &["diff", "--junit", "riir.xml"]);
    assert_eq!(out.status.code(), Some(1), "{}", text(&out));
    let shown = text(&out);
    for part in [
        "corpus/b.csv",
        "`out.json` differs at line 2",
        "1,0",
        "2 compared",
    ] {
        assert!(shown.contains(part), "{part}: {shown}");
    }
    let xml = std::fs::read_to_string(dir.join("riir.xml")).unwrap();
    assert!(
        xml.contains("message=\"`out.json` differs at line 2\""),
        "{xml}"
    );
    assert_eq!(names(&dir), ["corpus", "riir.toml", "riir.xml"]);

    let report = json(&dir, &[]);
    let file = &report["cases"][1]["files"][0];
    assert_eq!(
        (&file["path"], &file["problem"]),
        (&"out.json".into(), &"content".into())
    );
    assert_eq!(file["first_diff"]["line"], 2);
    assert_eq!(report["files"]["compared"], 2);

    // A difference on record works as for any other output.
    let accept = "[[diff.accept]]\ncase = \"corpus/b.csv\"\nreason = \"zero means unknown\"\n";
    std::fs::write(
        dir.join("riir.toml"),
        format!("{CONVERTER}{line}\n\n{accept}"),
    )
    .unwrap();
    let out = riir(&dir, &["diff"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(text(&out).contains("zero means unknown"), "{}", text(&out));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn typos_in_the_contract_are_errors() {
    let contract = |files: &str| {
        format!(
            "[diff]\nold = 'echo x'\nnew = 'echo x'\ninputs = ['corpus']\n\n[diff.files]\n{files}\n"
        )
    };
    let dir = project("typos", "");
    for (files, says) in [
        ("comapre = ['out.json']", "comapre"),
        ("ignore = ['']", "ignore pattern"),
        ("compare = ['corpus']", "already there"),
        ("compare = ['out.json']", "no case wrote `out.json`"),
    ] {
        std::fs::write(dir.join("riir.toml"), contract(files)).unwrap();
        let out = riir(&dir, &["diff"]);
        assert!(
            !out.status.success() && text(&out).contains(says),
            "{files}: {}",
            text(&out)
        );
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// cmd has its own quoting, and Windows its own ways to write a path.
#[cfg(windows)]
#[test]
fn files_are_compared_on_windows() {
    let dir = project(
        "windows & cmd",
        "[diff]\nold = 'type {} > {out}/a.txt'\nnew = 'type {}> {out}\\a.txt'\ninputs = ['corpus']\nruns = 2\n",
    );
    let report = json(&dir, &[]);
    assert_eq!(report["matched"], 2, "{report}");
    assert_eq!(report["files"]["compared"], 2, "{report}");

    let report = json(&dir, &["--new", "echo other> {out}/a.txt"]);
    assert_eq!(
        report["cases"][0]["problems"][0],
        "`{out}/a.txt` differs at line 1"
    );
    // An output that mentions the path of `{out}` shows it by its name. `echo` prints the quotes.
    let commands = |old: &'static str, new: &'static str| {
        json(
            &dir,
            &[
                "--inputs", "corpus", "--runs", "1", "--old", old, "--new", new,
            ],
        )
    };
    let at = "mkdir {out}/sub & echo at {out}";
    let report = commands(at, at);
    assert_eq!(report["matched"], 2, "{report}");
    let report = commands(at, "echo in {out}");
    let first = report["cases"][0]["first_diff"]["old"].as_str().unwrap();
    assert!(first.starts_with("at \"{out}\""), "{report}");
    let problems = report["cases"][0]["problems"].to_string();
    assert!(
        problems.contains("`{out}/sub` is missing in new"),
        "{report}"
    );
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = 'type {} > Out.txt'\nnew = 'type {} > out.txt'\ninputs = ['corpus']\nfiles = { compare = ['out.txt'] }\n",
    )
    .unwrap();
    let report = json(&dir, &[]);
    assert_eq!(
        report["failed"], 2,
        "a name in another case is another name: {report}"
    );
    let report = json(&dir, &["--old", "type {} > out.txt & attrib +r out.txt"]);
    let problem = report["cases"][0]["problems"][0].as_str().unwrap();
    assert!(problem.contains("has permissions"), "{report}");
    let report = json(&dir, &["--old", "type {} > out.txt"]);
    assert_eq!(report["matched"], 2, "{report}");
    assert_eq!(names(&dir), ["corpus", "riir.toml"]);
    let _ = std::fs::remove_dir_all(&dir);
}

/// Whatever the programs do to their files, nothing of ours stays behind: with a temporary directory
/// of its own, other tests that run at the same time have no say in it.
#[cfg(unix)]
#[test]
fn the_temporary_directory_ends_up_empty() {
    let dir = project("temporary", "");
    let ours = dir.join("tmp");
    for (old, new, code) in [
        // Read-only, all the way down.
        (
            "mkdir -p {out}/d/e; touch {out}/d/e/f; chmod 500 {out}/d/e {out}/d {out}",
            "mkdir -p {out}/d/e; touch {out}/d/e/f; chmod 500 {out}/d/e {out}/d {out}",
            0,
        ),
        (
            "rm -r {out}; echo x > {out}",
            "rm -r {out}; echo x > {out}",
            0,
        ),
        ("echo x > {out}/a", "rm -r {out}", 1),
        ("echo x >> {}", "echo y >> {}", 1),
    ] {
        std::fs::create_dir_all(&ours).unwrap();
        let contract = format!("[diff]\nold = '{old}'\nnew = '{new}'\ninputs = ['corpus']\n");
        std::fs::write(dir.join("riir.toml"), contract).unwrap();
        // Generated inputs and their shrinking use it too.
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(["diff", "--runs", "2", "--fuzz", "3", "--seed", "1"])
            .current_dir(&dir)
            .env("TMPDIR", &ours)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(code), "{old}: {}", text(&out));
        assert_eq!(names(&ours), [""; 0], "{old}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}
