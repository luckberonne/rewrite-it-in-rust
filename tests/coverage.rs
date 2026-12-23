//! End to end: the lines before the verdict say what the run covered, and no more than that.
#![cfg(unix)]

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

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn project(name: &str, contract: &str, files: &[(&str, usize)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-coverage-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    for (file, size) in files {
        std::fs::write(dir.join("in").join(file), "x".repeat(*size)).unwrap();
    }
    dir
}

/// Same program twice: the port is right on everything that was run.
const SAME: &str =
    "[diff]\nold = \"wc -c < {}\"\nnew = \"wc -c < {}\"\ninputs = [\"in\"]\nclean_env = true\n";

#[test]
fn a_small_corpus_in_utc_says_so_in_every_report() {
    let dir = project("small", SAME, &[("a.txt", 293), ("b.txt", 10)]);
    let o = riir(&dir, &["diff"]);
    let text = out(&o);
    assert!(o.status.success(), "{text}");
    assert!(
        text.contains("ran 2 case(s) · largest input 293 B"),
        "{text}"
    );
    assert!(text.contains("clean_env fixed LANG=C TZ=UTC"), "{text}");
    assert!(text.contains("every input is under 64 KiB"), "{text}");
    assert!(text.contains("one time zone only"), "{text}");
    let md = out(&riir(&dir, &["diff", "--markdown"]));
    assert!(md.contains("- ran 2 case(s) · largest input 293 B"), "{md}");
    assert!(md.contains("- hint: one time zone only"), "{md}");
    let json = out(&riir(&dir, &["diff", "--json"]));
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(v["coverage"]["cases"], 2);
    assert_eq!(v["coverage"]["largest_input_bytes"], 293);
    assert_eq!(v["coverage"]["fixed_by_clean_env"][1], "TZ=UTC");
    assert_eq!(v["coverage"]["hints"].as_array().unwrap().len(), 2, "{v}");
}

#[test]
fn a_big_input_and_a_zone_in_a_case_leave_no_hint() {
    let contract = format!(
        "{}\n[[diff.case]]\nname = \"zone\"\nargs = \"\"\nenv = {{ TZ = \"Asia/Tokyo\" }}\n",
        SAME
    );
    let dir = project("good", &contract, &[("big.txt", 128 * 1024), ("b.txt", 10)]);
    let o = riir(&dir, &["diff", "--markdown"]);
    let md = out(&o);
    assert!(md.contains("largest input 128 KiB"), "{md}");
    assert!(!md.contains("hint:"), "{md}");
}

#[test]
fn a_failing_run_keeps_its_exit_code_and_gets_no_hints() {
    let contract = SAME.replace("new = \"wc -c < {}\"", "new = \"echo 0 < {}\"");
    let dir = project("fails", &contract, &[("a.txt", 20)]);
    let o = riir(&dir, &["diff"]);
    assert_eq!(o.status.code(), Some(1), "{}", out(&o));
    let text = out(&o);
    assert!(text.contains("ran 1 case(s)"), "{text}");
    assert!(!text.contains("→"), "{text}");
}

#[test]
fn a_command_that_can_not_run_is_not_a_wrong_port_and_has_no_speed() {
    // One case matches, the others fail in their preparation: nothing was compared there.
    let contract = "[diff]\nold = \"sleep 0.05; echo hi\"\nnew = \"echo hi\"\ncwd = \"fresh\"\nruns = 3\n\n[[diff.case]]\nname = \"ok\"\n\n[[diff.case]]\nname = \"broken\"\nbefore = \"false\"\n";
    let dir = project("cant", contract, &[]);
    let o = riir(&dir, &["diff"]);
    let text = out(&o);
    assert_eq!(o.status.code(), Some(1), "{text}");
    assert!(!text.contains("lazingly"), "{text}");
    assert!(!text.contains("faster"), "{text}");
    assert!(!text.contains("⏱"), "{text}");
    assert!(text.contains("nothing shows the port wrong"), "{text}");
    let json = out(&riir(&dir, &["diff", "--json"]));
    let v: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert!(v["speedup"].is_null(), "{v}");
}

#[test]
fn options_the_help_lists_and_no_case_runs_are_counted() {
    let tool = "case \"$1\" in --help) printf 'usage: t\\n  -a  all\\n  -b  brief\\n' ;; *) echo ok ;; esac";
    let contract = "[diff]\nold = \"sh tool.sh\"\nnew = \"sh tool.sh\"\nhelp = \"--help\"\n\n[[diff.case]]\nname = \"a\"\nargs = \"-a\"\n";
    let dir = project("options", contract, &[]);
    std::fs::write(dir.join("tool.sh"), tool).unwrap();
    let text = out(&riir(&dir, &["diff"]));
    assert!(text.contains("1 of 2 options run"), "{text}");
    assert!(
        text.contains("1 of 2 options in the help are run by no case"),
        "{text}"
    );
}

#[test]
fn options_run_in_steps_are_counted_too() {
    let tool = "case \"$1\" in --help) printf 'usage: t\\n  -a  all\\n  -b  brief\\n' ;; *) echo ok ;; esac";
    let contract = "[diff]\nold = \"sh {root}/tool.sh\"\nnew = \"sh {root}/tool.sh\"\nhelp = \"--help\"\ncwd = \"fresh\"\n\n[[diff.case]]\nname = \"a\"\nsteps = [\"-a\", \"-b\"]\n";
    let dir = project("options-steps", contract, &[]);
    std::fs::write(dir.join("tool.sh"), tool).unwrap();
    let text = out(&riir(&dir, &["diff"]));
    assert!(text.contains("2 of 2 options run"), "{text}");
    assert!(!text.contains("run by no case"), "{text}");
}
