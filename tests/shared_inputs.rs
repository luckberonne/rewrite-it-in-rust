//! `--jobs` with cases that use the same input file, in folders of their own (`cwd = "fresh"`).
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
  *) sleep 0.05 ;;
esac
if [ "$KIND" = read ]; then cat "$RIIR_INPUT"; else echo done; fi
rmdir "$MARKS/run-$$"
"#;

fn fresh(name: &str, kinds: &[&str], cwd: &str) -> PathBuf {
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
        "[diff]\nold = 'sh {} {{}}'\nnew = 'if [ \"$KIND\" = read ]; then cat \"{}/$FILE\"; else echo done; fi'\nruns = 1\n{cwd}[diff.env]\nMARKS = '{}'\n",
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
    let dir = fresh("readers", &["read"; 16], "cwd = \"fresh\"\n");
    let (code, many) = report(&dir, "5");
    assert_eq!(code, Some(0), "{many}");
    assert!(at_once(&dir) > 2, "{many}");
    let notes = many["parallel"]["notes"].to_string();
    assert!(notes.contains("16 case(s) use an input file"), "{notes}");
    assert_eq!(many["parallel"]["rechecked"].as_array().unwrap().len(), 0);
}

#[test]
fn without_a_folder_of_its_own_a_shared_file_is_not_shared() {
    let dir = fresh("apart", &["read"; 8], "");
    let (code, many) = report(&dir, "5");
    assert_eq!(code, Some(0), "{many}");
    // One case of `a` and one of `b`.
    assert!(at_once(&dir) <= 2 * 2, "{many}");
    let notes = many["parallel"]["notes"].to_string();
    assert!(notes.contains("they don't run together (with"), "{notes}");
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
        let dir = fresh(kind, &kinds, "cwd = \"fresh\"\n");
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
