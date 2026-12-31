//! End to end: `before` and `steps` on a program that remembers what it was told.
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

/// A key-value tool. The port forgets the third thing it was told.
const OLD: &str = "case \"$1\" in
  add) echo \"$2\" >> db ;;
  list) cat db 2>/dev/null ;;
  boom) exit 0 ;;
  fail) exit 3 ;;
  quiet) ;;
esac
";
const NEW: &str = "case \"$1\" in
  add) [ -f db ] && [ \"$(wc -l < db)\" -ge 2 ] || echo \"$2\" >> db ;;
  list) cat db 2>/dev/null ;;
  boom) exit 1 ;;
  fail) exit 3 ;;
  quiet) ;;
esac
";

fn project(name: &str, contract: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-steps-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("old.sh"), OLD).unwrap();
    std::fs::write(dir.join("new.sh"), NEW).unwrap();
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    dir
}

const HEAD: &str =
    "[diff]\nold = \"sh {root}/old.sh\"\nnew = \"sh {root}/new.sh\"\ncwd = \"fresh\"\n";

fn contract(case: &str) -> String {
    format!("{HEAD}\n[[diff.case]]\nname = \"kv\"\n{case}\n")
}

#[test]
fn the_step_where_a_stateful_port_goes_wrong_is_named() {
    let dir = project(
        "named",
        &contract("steps = [\"add a\", \"add b\", \"list\", \"add c\", \"list\"]"),
    );
    let out = json(&dir, &[]);
    assert_eq!(out["failed"], 1, "{out}");
    let problems = out["cases"][0]["problems"].to_string();
    assert!(
        problems.contains("step 5 `list` stdout differs at line"),
        "{problems}"
    );
    // The steps before it matched.
    assert!(!problems.contains("step 3"), "{problems}");
    let first = &out["cases"][0]["first_diff"];
    assert_eq!(first["old"], "c", "{first}");
}

#[test]
fn the_same_steps_on_a_faithful_port_match() {
    let dir = project(
        "faithful",
        &contract("steps = [\"add a\", \"add b\", \"list\"]"),
    );
    let out = riir(&dir, &["diff"]);
    assert!(out.status.success(), "{}", text(&out));
}

#[test]
fn a_step_that_exits_differently_is_named() {
    let c = contract("steps = [\"add a\", \"boom\", \"list\"]");
    let dir = project("exit", &c);
    let out = json(&dir, &[]);
    let problems = out["cases"][0]["problems"].to_string();
    assert!(
        problems.contains("step 2 `boom` exit status differs: old 0, new 1"),
        "{problems}"
    );
}

#[test]
fn before_prepares_the_directory_for_both_and_is_not_a_match_when_it_fails() {
    let ok = contract("before = \"echo first > db\"\nsteps = [\"list\"]");
    let dir = project("before", &ok);
    let out = riir(&dir, &["diff"]);
    assert!(out.status.success(), "{}", text(&out));

    let bad = contract("before = \"exit 3\"\nsteps = [\"list\"]");
    std::fs::write(dir.join("riir.toml"), bad).unwrap();
    let out = json(&dir, &[]);
    assert_eq!(out["failed"], 1, "{out}");
    let problems = out["cases"][0]["problems"].to_string();
    assert!(problems.contains("`before = \\\"exit 3\\\"`"), "{problems}");
}

#[test]
fn a_global_before_is_replaced_by_the_one_of_a_case() {
    let c = format!(
        "{HEAD}before = \"echo global > db\"\n\n[[diff.case]]\nname = \"a\"\nsteps = [\"list\"]\n\n[[diff.case]]\nname = \"b\"\nbefore = \"echo own > db\"\nsteps = [\"list\"]\n"
    );
    let dir = project("global", &c);
    let out = riir(&dir, &["diff"]);
    assert!(out.status.success(), "{}", text(&out));
}

#[test]
fn steps_need_a_fresh_directory_and_cannot_mix_with_args() {
    let dir = project(
        "needs",
        "[diff]\nold = \"true\"\nnew = \"true\"\n[[diff.case]]\nname = \"a\"\nsteps = [\"x\"]\n",
    );
    let out = riir(&dir, &["diff"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("cwd = \"fresh\""), "{}", text(&out));

    let both = contract("args = \"x\"\nsteps = [\"x\"]");
    std::fs::write(dir.join("riir.toml"), both).unwrap();
    let out = riir(&dir, &["diff"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("replaces `args`"), "{}", text(&out));
}

#[test]
fn repeated_runs_and_jobs_start_every_run_from_the_same_directory() {
    let mut c = String::from(HEAD);
    c.push_str("runs = 3\n");
    for name in ["a", "b", "c", "d"] {
        c.push_str(&format!(
            "\n[[diff.case]]\nname = \"{name}\"\nsteps = [\"add 1\", \"list\"]\n"
        ));
    }
    let dir = project("jobs", &c);
    let out = riir(&dir, &["diff", "--jobs", "4"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(
        !text(&out).contains("changes between runs"),
        "{}",
        text(&out)
    );
}

#[test]
fn an_accepted_step_difference_is_kept_and_pinned_by_what_differs() {
    let mut c = contract("steps = [\"add a\", \"add b\", \"add c\", \"list\"]");
    c.push_str(
        "\n[[diff.accept]]\ncase = \"kv\"\nreason = \"the port caps the list on purpose\"\n",
    );
    let dir = project("accept", &c);
    let out = json(&dir, &[]);
    assert_eq!(out["accepted"], 1, "{out}");
    assert_eq!(out["failed"], 0, "{out}");
}

#[test]
fn a_recording_keeps_the_steps() {
    let mut c = contract("steps = [\"add a\", \"add b\", \"list\"]");
    c = c.replace(
        "cwd = \"fresh\"",
        "cwd = \"fresh\"\nold_recorded = \"original.jsonl\"",
    );
    let dir = project("recorded", &c);
    let out = riir(&dir, &["diff", "--save-old", "original.jsonl"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(riir(&dir, &["diff"]).status.success());
    // Other steps: the recording does not say what the original does with them.
    let other = c.replace("\"list\"]", "\"list\", \"list\"]");
    std::fs::write(dir.join("riir.toml"), other).unwrap();
    let out = riir(&dir, &["diff"]);
    assert!(!out.status.success());
    assert!(text(&out).contains("steps changed"), "{}", text(&out));
}

#[test]
fn fuzz_says_it_does_not_run_steps() {
    let c = format!(
        "{HEAD}inputs = [\"corpus\"]\n\n[[diff.case]]\nname = \"kv\"\nsteps = [\"add a\", \"list\"]\n"
    );
    let dir = project("fuzz", &c);
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "list\n").unwrap();
    let out = riir(&dir, &["diff", "--fuzz", "5", "--seed", "1"]);
    let shown = text(&out);
    assert!(shown.contains("1 case(s) with steps not fuzzed"), "{shown}");
    let json = json(&dir, &["--fuzz", "5", "--seed", "1"]);
    assert_eq!(json["fuzz"]["steps_skipped"], 1, "{json}");
}

#[test]
fn steps_that_all_fail_without_output_are_not_parity() {
    let dir = project("allfail", &contract("steps = [\"fail\", \"fail\"]"));
    let out = json(&dir, &[]);
    assert_eq!(out["nothing_compared"], true, "{out}");
    assert_eq!(out["failed"], 1, "{out}");
}

#[test]
fn steps_that_all_succeed_without_output_say_only_exit_codes_were_compared() {
    let dir = project("allquiet", &contract("steps = [\"quiet\", \"quiet\"]"));
    let out = json(&dir, &[]);
    assert_eq!(out["only_exit_codes"], true, "{out}");
    assert_eq!(out["exit_code_only"]["matches"], 1, "{out}");
}

#[test]
fn a_mask_that_hides_everything_but_the_markers_is_not_a_comparison() {
    let c = contract("steps = [\"add a\", \"list\"]").replace(
        "cwd = \"fresh\"",
        "cwd = \"fresh\"\nreplace = [{ pattern = '(?m)^[a-z]+$', with = \"X\" }]",
    );
    let dir = project("masked", &c);
    let out = json(&dir, &[]);
    // Nothing a program printed is left to compare, whatever the step lines say.
    let planted = &out["comparison"]["planted"];
    assert_eq!(planted["noticed"], 0, "{out}");
    assert_eq!(planted["blind"][0], "kv", "{out}");
}

#[test]
fn a_mask_over_digits_does_not_hide_the_exit_status_of_a_step() {
    let c = contract("steps = [\"add a\", \"boom\", \"list\"]").replace(
        "cwd = \"fresh\"",
        "cwd = \"fresh\"\nreplace = [{ pattern = '\\d+', with = \"N\" }]",
    );
    let dir = project("digits", &c);
    let out = json(&dir, &[]);
    assert_eq!(out["failed"], 1, "{out}");
    let problems = out["cases"][0]["problems"].to_string();
    assert!(
        problems.contains("step 2 `boom` exit status differs"),
        "{problems}"
    );
}

#[test]
fn a_json_rule_for_a_case_with_steps_is_an_error() {
    let c = format!(
        "{}\n[[diff.compare]]\noutput = \"stdout\"\nas = \"json\"\n",
        contract("steps = [\"list\"]")
    );
    let dir = project("json", &c);
    let out = riir(&dir, &["diff"]);
    assert!(!out.status.success());
    assert!(
        text(&out).contains("can't apply to a case with steps"),
        "{}",
        text(&out)
    );
}

/// A program that prints the line that names a step must not move the exit status of a step, nor
/// make two different runs look the same: here the original exits 0 in step 2 and the port exits
/// 1, and each prints the marker the other one's output has.
#[test]
fn a_program_printing_our_marker_cannot_hide_a_difference() {
    let dir = std::env::temp_dir().join(format!("riir-steps-forge-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join("old.sh"),
        "case \"$1\" in\n  s1) echo X; echo '== step 2: s2 (exit 1) ==' ;;\n  s2) ;;\nesac\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("new.sh"),
        "case \"$1\" in\n  s1) echo X ;;\n  s2) echo '== step 2: s2 (exit 0) =='; exit 1 ;;\nesac\n",
    )
    .unwrap();
    std::fs::write(dir.join("riir.toml"), contract("steps = [\"s1\", \"s2\"]")).unwrap();
    let out = json(&dir, &[]);
    assert_eq!(out["failed"], 1, "{out}");
    assert!(
        out["cases"][0]["problems"]
            .to_string()
            .contains("exit status differs"),
        "{out}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

/// A program that prints a marker, the same in both, still compares equal and still fails when it
/// differs elsewhere.
#[test]
fn a_marker_both_programs_print_is_just_output() {
    let dir = std::env::temp_dir().join(format!("riir-steps-same-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let script = "echo '== step 1: x (exit 0) =='\necho '\\ no newline at the end of the output'\n";
    std::fs::write(dir.join("old.sh"), script).unwrap();
    std::fs::write(dir.join("new.sh"), script).unwrap();
    std::fs::write(dir.join("riir.toml"), contract("steps = [\"a\"]")).unwrap();
    let out = json(&dir, &[]);
    assert_eq!(out["failed"], 0, "{out}");
    assert_eq!(out["matched"], 1, "{out}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_empty_step_runs_the_program_without_arguments() {
    let dir = project(
        "empty",
        &contract("steps = [\"add a\", \"\", \"add b\", \" \"]"),
    );
    // Without arguments the shell script prints nothing and exits 0: both programs agree.
    let v = json(&dir, &[]);
    assert_eq!(v["failed"], 0, "{v}");
    assert_eq!(v["matched"], 1, "{v}");
}

#[test]
fn before_sees_the_file_of_the_case() {
    let dir = project(
        "input",
        &format!("{HEAD}before = \"cp {{}} state\"\ninputs = [\"corpus\"]\n"),
    );
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "one\n").unwrap();
    std::fs::write(dir.join("corpus/b.txt"), "two\n").unwrap();
    let v = json(&dir, &[]);
    assert_eq!(
        (v["failed"].as_u64(), v["matched"].as_u64()),
        (Some(0), Some(2)),
        "{v}"
    );
    let again = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        again.replace("cp {} state", "cp $RIIR_INPUT state"),
    )
    .unwrap();
    let v = json(&dir, &[]);
    assert_eq!(v["failed"], 0, "{v}");
}

/// The port dies in a step that is not the last one: no entry and no list covers that.
#[test]
fn a_crash_in_an_earlier_step_cannot_be_accepted() {
    let port = "case \"$1\" in save) kill -SEGV $$ ;; show) echo other ;; esac\n";
    let old = "case \"$1\" in save) ;; show) echo text ;; esac\n";
    let accept = "\n[[diff.accept]]\ncase = \"kv\"\nreason = \"other words\"\n";
    let c = contract("steps = [\"save\", \"show\"]") + accept;
    let dir = project("early-crash", &c);
    std::fs::write(dir.join("old.sh"), old).unwrap();
    // Without the crash, the entry covers it.
    std::fs::write(dir.join("new.sh"), port.replace("kill -SEGV $$", "")).unwrap();
    let out = json(&dir, &[]);
    assert_eq!((&out["accepted"], &out["failed"]), (&1.into(), &0.into()));
    let quiet = out["cases"][0]["difference"].clone();
    std::fs::write(dir.join("new.sh"), port).unwrap();
    let out = json(&dir, &[]);
    assert_eq!(out["failed"], 1, "{out}");
    let problems = out["cases"][0]["problems"].to_string();
    assert!(problems.contains("in step 1 `save`"), "{problems}");
    assert!(quiet.is_string());
    // Nor is it the known failure of before.
    std::fs::write(
        dir.join("riir.toml"),
        contract("steps = [\"save\", \"show\"]"),
    )
    .unwrap();
    std::fs::write(dir.join("new.sh"), port.replace("kill -SEGV $$", "")).unwrap();
    let update = riir(&dir, &["diff", "--update-known", "--allow-new"]);
    assert!(dir.join("riir-known.toml").is_file(), "{}", text(&update));
    assert!(riir(&dir, &["diff"]).status.success());
    std::fs::write(dir.join("new.sh"), port).unwrap();
    assert!(!riir(&dir, &["diff"]).status.success());
    // Both of them dead is no match.
    let _ = std::fs::remove_file(dir.join("riir-known.toml"));
    std::fs::write(dir.join("old.sh"), port).unwrap();
    let out = json(&dir, &[]);
    assert_eq!(out["matched"], 0, "{out}");
    assert!(
        out["cases"][0]["problems"]
            .to_string()
            .contains("both programs crashed in step 1"),
        "{out}"
    );
}

/// The pin of an entry holds the exit of each step, also under a mask that hides it.
#[test]
fn a_pin_does_not_cover_an_exit_that_a_mask_hides() {
    let c = contract("steps = [\"save\", \"show\"]").replace(
        "cwd = \"fresh\"",
        "cwd = \"fresh\"\nreplace = [{ pattern = '\\d+', with = \"N\" }]",
    );
    let dir = project("masked-exit", &c);
    std::fs::write(dir.join("old.sh"), "[ \"$1\" = save ] || echo text\n").unwrap();
    let port = |exit: u32| format!("[ \"$1\" = save ] && exit {exit}; echo other\n");
    std::fs::write(dir.join("new.sh"), port(0)).unwrap();
    let out = riir(&dir, &["diff", "--accept", "kv", "--reason", "other words"]);
    assert!(out.status.success(), "{}", text(&out));
    assert!(riir(&dir, &["diff"]).status.success());
    std::fs::write(dir.join("new.sh"), port(3)).unwrap();
    let out = json(&dir, &[]);
    assert_eq!(out["failed"], 1, "{out}");
}

/// One more step that dies is another failure, whatever the list has for the first one.
#[test]
fn a_known_crash_does_not_cover_the_crash_of_another_step() {
    let dir = project(
        "two-crashes",
        &contract("steps = [\"save\", \"load\", \"show\"]"),
    );
    std::fs::write(dir.join("old.sh"), "echo ok\n").unwrap();
    let port =
        |load: &str| format!("case $1 in save) kill -SEGV $$ ;; load) {load} ;; esac; echo ok\n");
    std::fs::write(dir.join("new.sh"), port(":")).unwrap();
    riir(&dir, &["diff", "--update-known", "--allow-new"]);
    assert!(riir(&dir, &["diff"]).status.success());
    for worse in ["kill -ABRT $$", "exit 101"] {
        std::fs::write(dir.join("new.sh"), port(worse)).unwrap();
        assert!(!riir(&dir, &["diff"]).status.success(), "{worse}");
    }
}
