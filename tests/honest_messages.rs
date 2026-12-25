//! What the tool says when it could not look: cases that were not compared, files it could not
//! read, and paths a port cannot print.
#![cfg(unix)]

use std::path::{Path, PathBuf};
use std::process::Command;

fn riir(dir: &Path, args: &[&str]) -> String {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("riir")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned()
}

fn project(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-honest-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "hello\n").unwrap();
    for (file, text) in files {
        std::fs::write(dir.join(file), text).unwrap();
    }
    dir
}

#[test]
fn a_file_the_tool_cannot_read_is_not_an_unstable_original() {
    let contract = "[diff]\nold = \"true {}\"\nnew = \"true {}\"\ninputs = [\"corpus\"]\ncwd = \"fresh\"\nfiles = {}\nruns = 2\n[[diff.case]]\nname = \"locked\"\nbefore = \"echo x > a; chmod 000 a\"\n";
    let dir = project("unread", &[("riir.toml", contract)]);
    // Who runs as root reads it all the same.
    let probe = dir.join("probe");
    std::fs::write(&probe, "x").unwrap();
    Command::new("chmod")
        .arg("000")
        .arg(&probe)
        .status()
        .unwrap();
    if std::fs::read(&probe).is_ok() {
        return;
    }
    let text = riir(&dir, &["diff"]);
    assert!(text.contains("can't be read in old"), "{text}");
    assert!(!text.contains("changes"), "{text}");
    let text = riir(&dir, &["diff", "--self-check"]);
    assert!(
        text.contains("this tool could not read `{out}/a`"),
        "{text}"
    );
    assert!(!text.contains("in two ways"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_case_that_was_not_compared_is_named_with_its_arguments() {
    let contract = "[diff]\nold = \"sh wait.sh\"\nnew = \"sh wait.sh\"\ntimeout = 1\nruns = 1\n[[diff.case]]\nname = \"forever\"\nargs = \"--window 99\"\n";
    let dir = project(
        "limit",
        &[("riir.toml", contract), ("wait.sh", "sleep 30\n")],
    );
    let text = riir(&dir, &["diff"]);
    assert!(
        text.contains("`forever`, arguments `--window 99`"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn self_check_says_that_a_warning_names_the_originals_file() {
    let contract = "[diff]\nold = \"python3 -B {root}/t.py {}\"\nnew = \"true {}\"\ninputs = [\"corpus\"]\nstderr = \"strict\"\ncwd = \"fresh\"\n";
    let dir = project(
        "warned",
        &[
            ("riir.toml", contract),
            (
                "m.py",
                "import warnings\nwarnings.warn('old', FutureWarning)\n",
            ),
            ("t.py", "import m\nprint(1)\n"),
        ],
    );
    if Command::new("python3").arg("--version").output().is_err() {
        return;
    }
    let text = riir(&dir, &["diff", "--self-check"]);
    assert!(
        text.contains("warning of the original's interpreter"),
        "{text}"
    );
    assert!(text.contains("m\\.py:"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_generated_case_that_was_not_compared_is_named_with_the_arguments_it_ran() {
    let contract = "[diff]\nold = \"sh wait.sh {}\"\nnew = \"sh wait.sh {}\"\ninputs = [\"corpus\"]\ntimeout = 1\nruns = 1\n[diff.fuzz]\nargs = [[\"--slow\"], [\"-L\", \"{input_word}\"]]\n";
    let script = "case \" $* \" in *\" --slow \"*) sleep 30;; esac\necho ok\n";
    let dir = project(
        "limit-fuzz",
        &[("riir.toml", contract), ("wait.sh", script)],
    );
    let text = riir(&dir, &["diff", "--fuzz", "8", "--seed", "3", "--json"]);
    // What goes to stderr follows the report.
    let mut reports = serde_json::Deserializer::from_str(&text[text.find('{').unwrap()..])
        .into_iter::<serde_json::Value>();
    let json = reports.next().unwrap().unwrap();
    let limited: Vec<&str> = json["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["limit_args"].as_str())
        .collect();
    assert!(!limited.is_empty(), "{text}");
    assert!(limited.iter().all(|a| a.contains("--slow")), "{limited:?}");
    assert!(!text.contains("RIIR_ARG"), "{text}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn long_and_control_arguments_are_shown_escaped_and_cut() {
    let long = "a".repeat(100_000);
    let contract = format!(
        "[diff]\nold = \"sh wait.sh\"\nnew = \"sh wait.sh\"\ntimeout = 1\nruns = 1\n[[diff.case]]\nname = \"forever\"\nargs = \"'\\u001b[31m' {long}\"\n"
    );
    let dir = project(
        "limit-long",
        &[("riir.toml", &contract), ("wait.sh", "sleep 30\n")],
    );
    let text = riir(&dir, &["diff"]);
    assert!(text.contains("\\u{1b}[31m"), "{:.600}", text);
    assert!(!text.contains('\u{1b}'), "{:.600}", text);
    assert!(text.len() < 5_000, "{}", text.len());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn self_check_takes_a_line_about_the_input_for_the_programs_answer() {
    if Command::new("python3").arg("--version").output().is_err() {
        return;
    }
    let contract = "[diff]\nold = \"python3 -B {root}/lint.py {}\"\nnew = \"true {}\"\ninputs = [\"src\"]\ncwd = \"fresh\"\n";
    for (name, warning) in [("lint", "Warning: x"), ("lint-own", "StyleWarning: x")] {
        let script = format!("import sys\nprint(sys.argv[1] + ':3: {warning}')\n");
        let dir = project(name, &[("riir.toml", contract), ("lint.py", &script)]);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/in.py"), "x = 1\n").unwrap();
        let text = riir(&dir, &["diff", "--self-check"]);
        assert!(text.contains("the original against itself"), "{text}");
        assert!(!text.contains("warning of the original"), "{text}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
