//! `--jobs` with cases that use the same input file: apart, unless the contract says that the
//! programs only read their inputs (`inputs_read_only`).
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::time::Duration;

/// `old` reads the input, as the port's options do over one file; `new` prints what it held at
/// first, from a copy that no case touches. A case that read what another one wrote differs.
const TOOL: &str = r#"
# Who else is running, to show that cases do run together.
mkdir "$MARKS/run-$$"
ls -d "$MARKS"/run-* | wc -l >> "$MARKS/seen"
case "$KIND" in
  edit) echo spoiled >> "$RIIR_INPUT"; sleep 0.2 ;;
  # Writes and puts back both the text and the date: only the time of the inode is left.
  undo) cp -p "$RIIR_INPUT" keep; echo spoiled >> "$RIIR_INPUT"; sleep 0.2; cat keep > "$RIIR_INPUT"; touch -r keep "$RIIR_INPUT"; rm keep ;;
  # A file next to the input, gone before the end.
  beside) echo lock > "$RIIR_INPUT.lock"; sleep 0.2; rm "$RIIR_INPUT.lock" ;;
  # Writes the other input, and puts back what it found there.
  other) b="$(dirname "$RIIR_INPUT")/b"; cp -p "$b" keep; echo spoiled >> "$b"; sleep 0.2; cat keep > "$b"; rm keep ;;
  # Waits for a person to have done something to an input.
  wait) touch "$MARKS/waiting"; while [ ! -e "$MARKS/go" ]; do sleep 0.02; done ;;
  *) sleep 0.05 ;;
esac
if [ "$KIND" = read ]; then cat "$RIIR_INPUT"; else echo done; fi
rmdir "$MARKS/run-$$"
"#;

const FRESH: &str = "cwd = \"fresh\"\n";
const READ_ONLY: &str = "cwd = \"fresh\"\ninputs_read_only = true\n";

fn fresh(name: &str, kinds: &[&str], keys: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-shared-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for folder in ["corpus", "kept", "marks"] {
        std::fs::create_dir_all(dir.join(folder)).unwrap();
    }
    for file in ["a", "b"] {
        for folder in ["corpus", "kept"] {
            std::fs::write(dir.join(folder).join(file), format!("text of {file}\n")).unwrap();
        }
    }
    std::fs::write(dir.join("tool.sh"), TOOL).unwrap();
    let at = |p: &str| dir.join(p).display().to_string();
    let mut contract = format!(
        "[diff]\nold = 'sh {} {{}}'\nnew = 'if [ \"$KIND\" = read ]; then cat \"{}/$FILE\"; else echo done; fi'\nruns = 1\n{keys}[diff.env]\nMARKS = '{}'\n",
        at("tool.sh"),
        at("kept"),
        at("marks"),
    );
    for (i, kind) in kinds.iter().enumerate() {
        let file = if i % 2 == 0 { "a" } else { "b" };
        contract.push_str(&format!(
            "[[diff.case]]\nname = '{i}-{kind}'\ninput = 'corpus/{file}'\nenv = {{ KIND = '{kind}', FILE = '{file}' }}\n"
        ));
    }
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    dir
}

fn report(dir: &Path, jobs: &str) -> (Option<i32>, Value) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "diff", "--json", "--jobs", jobs])
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let report = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    (out.status.code(), report)
}

/// The most programs that were running when one of them started.
fn at_once(dir: &Path) -> usize {
    let seen = std::fs::read_to_string(dir.join("marks/seen")).unwrap();
    let _ = std::fs::remove_file(dir.join("marks/seen"));
    seen.lines()
        .filter_map(|l| l.trim().parse().ok())
        .max()
        .unwrap_or(0)
}

fn outcomes(report: &Value) -> Vec<(String, bool)> {
    let cases = report["cases"].as_array().unwrap();
    cases
        .iter()
        .map(|c| (c["input"].to_string(), c["ok"].as_bool().unwrap()))
        .collect()
}

#[test]
fn readers_of_one_file_run_together() {
    let dir = fresh("readers", &["read"; 16], READ_ONLY);
    let (code, many) = report(&dir, "5");
    assert_eq!(code, Some(0), "{many}");
    assert!(at_once(&dir) > 2, "{many}");
    assert_eq!(many["coverage"]["inputs_read_only"], true, "{many}");
}

#[test]
fn unless_the_contract_says_so_a_shared_file_is_not_shared() {
    let dir = fresh("apart", &["read"; 8], FRESH);
    let (code, many) = report(&dir, "5");
    assert_eq!(code, Some(0), "{many}");
    // One case of `a` and one of `b`.
    assert!(at_once(&dir) <= 2 * 2, "{many}");
    let notes = many["parallel"]["notes"].to_string();
    assert!(
        notes.contains("they don't run together (a person may set `inputs_read_only = true`"),
        "{notes}"
    );
    assert!(notes.contains("do not add it yourself"), "{notes}");
    assert!(many["coverage"].get("inputs_read_only").is_none(), "{many}");
}

fn riir(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_cargo-riir"));
    command
        .arg("riir")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1");
    command
}

fn said(out: &Output) -> String {
    let text = |bytes: &[u8]| String::from_utf8_lossy(bytes).into_owned();
    text(&out.stdout) + &text(&out.stderr)
}

/// The run ended without a verdict, and says which file and what to do.
fn not_judged(out: &Output, file: &str) {
    let text = said(out);
    assert_eq!(out.status.code(), Some(2), "{text}");
    for part in [file, "inputs_read_only = true", "take the key out"] {
        assert!(text.contains(part), "no {part:?} in: {text}");
    }
    assert!(!text.contains("\"total\""), "a report: {text}");
}

#[test]
fn a_program_that_writes_an_input_ends_the_run_in_an_error() {
    for (kind, file) in [
        ("edit", "corpus/"),
        ("undo", "corpus/"),
        ("beside", "beside `corpus/"),
        ("other", "corpus/"),
    ] {
        let mut kinds = vec!["read"; 14];
        kinds.insert(2, kind);
        let dir = fresh(kind, &kinds, READ_ONLY);
        for jobs in ["1", "5"] {
            let out = riir(&dir, &["diff", "--json", "--jobs", jobs])
                .output()
                .unwrap();
            not_judged(&out, file);
        }
        if kind == "edit" {
            // Nothing was put back.
            let now = std::fs::read_to_string(dir.join("corpus/a")).unwrap();
            assert!(now.contains("spoiled"), "{now}");
        }
    }
}

/// Run the cases, do `edit` while the last one waits, and let it end.
fn while_running(dir: &Path, jobs: &str, edit: impl Fn()) -> Output {
    for mark in ["waiting", "go"] {
        let _ = std::fs::remove_file(dir.join("marks").join(mark));
    }
    let child = riir(dir, &["diff", "--jobs", jobs])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    for _ in 0..3000 {
        if dir.join("marks/waiting").exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    std::thread::sleep(Duration::from_millis(300));
    edit();
    std::fs::write(dir.join("marks/go"), "").unwrap();
    child.wait_with_output().unwrap()
}

#[test]
fn what_a_person_does_to_an_input_during_a_run_is_kept() {
    let dir = fresh("person", &["read", "read", "read", "read"], READ_ONLY);
    std::fs::write(dir.join("settings.txt"), "v1\n").unwrap();
    let mut contract = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    for name in ["s1", "s2"] {
        contract.push_str(&format!(
            "[[diff.case]]\nname = '{name}'\nstdin = 'settings.txt'\nargs = ''\nenv = {{ KIND = 'x' }}\n"
        ));
    }
    contract.push_str("[[diff.case]]\nname = 'last'\nargs = ''\nenv = { KIND = 'wait' }\n");
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    let (a, settings) = (dir.join("corpus/a"), dir.join("settings.txt"));
    for jobs in ["1", "5"] {
        std::fs::write(&a, "text of a\n").unwrap();
        let out = while_running(&dir, jobs, || std::fs::write(&a, "by a person\n").unwrap());
        not_judged(&out, "corpus/a");
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "by a person\n");

        let out = while_running(&dir, jobs, || std::fs::remove_file(&a).unwrap());
        not_judged(&out, "corpus/a");
        assert!(!a.exists());
        std::fs::write(&a, "text of a\n").unwrap();

        let out = while_running(&dir, jobs, || {
            std::fs::write(&settings, "v2 by a person\n").unwrap();
        });
        not_judged(&out, "settings.txt");
        let now = std::fs::read_to_string(&settings).unwrap();
        assert_eq!(now, "v2 by a person\n");
        std::fs::write(&settings, "v1\n").unwrap();
    }
}

/// Saving a failure under `.riir` is no change next to an input of the project's folder.
#[test]
fn a_difference_is_a_failure_also_next_to_the_contract() {
    let dir = fresh("root", &[], READ_ONLY);
    std::fs::write(dir.join("data.txt"), "some data\n").unwrap();
    let contract = "[diff]\nold = 'cat {}'\nnew = 'tr a e < {}'\nruns = 1\ncwd = \"fresh\"\ninputs_read_only = true\n[[diff.case]]\nname = 'c'\ninput = 'data.txt'\n";
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    let out = riir(&dir, &["diff", "--fuzz", "20"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1), "{}", said(&out));
    assert!(dir.join(".riir/findings").is_dir(), "{}", said(&out));
}

#[test]
fn every_report_says_that_the_key_is_on() {
    let dir = fresh("says", &["read"; 4], READ_ONLY);
    let run = |args: &[&str]| {
        let out = riir(&dir, args).output().unwrap();
        (out.status.code(), said(&out))
    };
    let key = "`inputs_read_only = true` in riir.toml: no input is put back";

    let (code, text) = run(&["diff", "--junit", "junit.xml", "--record"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains(key), "{text}");
    let junit = std::fs::read_to_string(dir.join("junit.xml")).unwrap();
    assert!(junit.contains(key), "{junit}");
    let history = std::fs::read_to_string(dir.join(".riir/history.jsonl")).unwrap();
    assert!(history.contains("\"inputs_read_only\":true"), "{history}");
    let (_, text) = run(&["status"]);
    assert!(text.contains("`inputs_read_only = true`"), "{text}");
    let (_, text) = run(&["status", "--json"]);
    assert!(text.contains("\"inputs_read_only\": true"), "{text}");

    let (_, text) = run(&["diff", "--self-check", "--fuzz", "3"]);
    assert!(text.contains(key), "{text}");
    let (_, text) = run(&["diff", "--self-check", "--fuzz", "3", "--json"]);
    assert!(text.contains(key), "{text}");

    let (code, text) = run(&["diff", "--save-old", "old.jsonl"]);
    assert_eq!(code, Some(0), "{text}");
    assert!(text.contains(key), "{text}");
    let recording = std::fs::read_to_string(dir.join("old.jsonl")).unwrap();
    assert!(
        recording.contains("\"inputs_read_only\":true"),
        "{recording}"
    );
    let (code, text) = run(&["diff", "--old-recorded", "old.jsonl"]);
    assert_eq!(code, Some(0), "{text}");

    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "pin"]);
    let (_, text) = run(&["gate", "--base", "HEAD"]);
    assert!(text.contains(&format!("note: {key}")), "{text}");
    let (_, text) = run(&["gate", "--base", "HEAD", "--json"]);
    let gate: Value = serde_json::from_str(&text[text.find('{').unwrap()..]).unwrap();
    assert!(gate["caveats"].to_string().contains(key), "{gate}");
}

/// Cases of `tool` over `a` and `b`; `new` answers each option wrong.
fn attack(name: &str, tool: &str, keys: &str) -> PathBuf {
    let dir = fresh(name, &[], keys);
    std::fs::write(dir.join("tool.sh"), tool).unwrap();
    let at = dir.join("tool.sh").display().to_string();
    let mut contract =
        format!("[diff]\nold = 'sh {at} old {{}}'\nnew = 'sh {at} new {{}}'\nruns = 1\n{keys}");
    for i in 0..16 {
        let file = if i % 2 == 0 { "a" } else { "b" };
        contract.push_str(&format!(
            "[[diff.case]]\nname = 'o{i}'\ninput = 'corpus/{file}'\nenv = {{ KIND = 'o{i}' }}\n"
        ));
    }
    std::fs::write(dir.join("riir.toml"), contract).unwrap();
    dir
}

fn same_as_one_job(dir: &Path) {
    let (code, one) = report(dir, "1");
    for _ in 0..3 {
        let (jobs_code, many) = report(dir, "8");
        assert_eq!(code, jobs_code, "{many}");
        assert_eq!(outcomes(&one), outcomes(&many), "{many}");
    }
}

/// Both programs print `busy` when another one holds the input: alike, so the port would pass.
#[test]
fn a_lock_on_the_input_hides_nothing_by_default() {
    if Command::new("flock").arg("--version").output().is_err() {
        return;
    }
    let tool = "exec 9<\"$2\"\nif ! flock -n 9; then echo busy; exit 0; fi\nsleep 0.05\necho \"$1 $KIND\"\n";
    same_as_one_job(&attack("flock", tool, FRESH));
}

#[test]
fn a_cache_beside_the_input_fails_nothing_by_default() {
    let tool = "echo \"$KIND\" > \"$2.cache\"\nsleep 0.03\ncat \"$2.cache\"\n";
    let dir = attack("cache", tool, FRESH);
    for file in ["a", "b"] {
        std::fs::write(dir.join(format!("corpus/{file}.cache")), "old\n").unwrap();
    }
    same_as_one_job(&dir);
}

/// `b` is another name of `a`, and one case writes it and puts it back.
#[test]
fn a_hard_link_is_the_file_it_links_to() {
    for (name, keys) in [("link-apart", FRESH), ("link-shared", READ_ONLY)] {
        let mut kinds = vec!["read"; 12];
        kinds[2] = "undo";
        let dir = fresh(name, &kinds, keys);
        for folder in ["corpus", "kept"] {
            std::fs::remove_file(dir.join(folder).join("b")).unwrap();
            std::fs::hard_link(dir.join(folder).join("a"), dir.join(folder).join("b")).unwrap();
        }
        if keys == READ_ONLY {
            let out = riir(&dir, &["diff", "--jobs", "5"]).output().unwrap();
            not_judged(&out, "corpus/");
            continue;
        }
        let (code, one) = report(&dir, "1");
        assert_eq!(code, Some(0), "{one}");
        for _ in 0..3 {
            let (jobs_code, many) = report(&dir, "5");
            assert_eq!(code, jobs_code, "{name}: {many}");
            assert_eq!(outcomes(&one), outcomes(&many), "{name}: {many}");
            assert_eq!(many["parallel"]["rechecked"].as_array().unwrap().len(), 0);
        }
    }
}

fn git(dir: &Path, args: &[&str]) {
    let named = [
        "-c",
        "user.name=t",
        "-c",
        "user.email=t@t",
        "-c",
        "commit.gpgsign=false",
    ];
    let out = Command::new("git")
        .args(named)
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}");
}

#[test]
fn guard_counts_the_key_as_weaker() {
    let dir = fresh("guard", &["read"; 2], FRESH);
    git(&dir, &["init", "-q"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-qm", "pin"]);
    let contract = std::fs::read_to_string(dir.join("riir.toml")).unwrap();
    let with = contract.replace(FRESH, READ_ONLY);
    std::fs::write(dir.join("riir.toml"), with).unwrap();
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "guard", "--base", "HEAD"])
        .current_dir(&dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stdout);
    assert_eq!(out.status.code(), Some(1), "{text}");
    assert!(text.contains("inputs_read_only went on"), "{text}");
}
