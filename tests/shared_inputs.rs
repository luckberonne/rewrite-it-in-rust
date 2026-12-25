//! `--jobs` with cases that use the same input file: apart, unless the contract says that the
//! programs only read their inputs (`inputs_read_only`).
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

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

fn untouched(dir: &Path) {
    for file in ["a", "b"] {
        let now = std::fs::read_to_string(dir.join("corpus").join(file)).unwrap();
        assert_eq!(now, format!("text of {file}\n"));
    }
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
    let notes = many["parallel"]["notes"].to_string();
    assert!(notes.contains("16 case(s) use an input file"), "{notes}");
    assert_eq!(many["parallel"]["rechecked"].as_array().unwrap().len(), 0);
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
        notes.contains("they don't run together (`inputs_read_only"),
        "{notes}"
    );
    assert!(many["coverage"].get("inputs_read_only").is_none(), "{many}");
}

#[test]
fn a_case_that_writes_the_shared_file_spoils_no_other() {
    let repeats = std::env::var("RIIR_REPEATS")
        .ok()
        .and_then(|r| r.parse().ok())
        .unwrap_or(3);
    for kind in ["edit", "undo", "beside"] {
        let mut kinds = vec!["read"; 14];
        kinds.insert(3, kind);
        kinds.insert(8, kind);
        let dir = fresh(kind, &kinds, READ_ONLY);
        let (code, one) = report(&dir, "1");
        for _ in 0..repeats {
            let (jobs_code, many) = report(&dir, "5");
            assert_eq!(code, jobs_code, "{kind}: {many}");
            assert_eq!(outcomes(&one), outcomes(&many), "{kind}: {many}");
            untouched(&dir);
            let rechecked = many["parallel"]["rechecked"].as_array().unwrap();
            assert!(
                !rechecked.is_empty(),
                "{kind}: the write was not seen: {many}"
            );
        }
    }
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
        let (code, one) = report(&dir, "1");
        assert_eq!(code, Some(0), "{one}");
        for _ in 0..3 {
            let (jobs_code, many) = report(&dir, "5");
            assert_eq!(code, jobs_code, "{name}: {many}");
            assert_eq!(outcomes(&one), outcomes(&many), "{name}: {many}");
            let seen = !many["parallel"]["rechecked"].as_array().unwrap().is_empty();
            assert_eq!(seen, keys == READ_ONLY, "{name}: {many}");
        }
    }
}

#[test]
fn guard_counts_the_key_as_weaker() {
    let dir = fresh("guard", &["read"; 2], FRESH);
    let git = |args: &[&str]| {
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
            .current_dir(&dir)
            .output()
            .unwrap();
        assert!(out.status.success(), "git {args:?}");
    };
    git(&["init", "-q"]);
    git(&["add", "-A"]);
    git(&["commit", "-qm", "pin"]);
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

/// Against the word of the contract, two cases of `a` write `b`: its readers still read it as it
/// was, and it ends as it was.
#[test]
fn a_write_to_the_input_of_another_case_is_undone() {
    let mut kinds = vec!["read"; 14];
    kinds.insert(2, "other");
    kinds.insert(8, "other");
    let dir = fresh("other", &kinds, READ_ONLY);
    let (code, one) = report(&dir, "1");
    for _ in 0..3 {
        let (jobs_code, many) = report(&dir, "5");
        assert_eq!(code, jobs_code, "{many}");
        assert_eq!(outcomes(&one), outcomes(&many), "{many}");
        untouched(&dir);
    }
}
