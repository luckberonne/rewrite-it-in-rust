//! End-to-end: `cargo riir next`, `cargo riir unit` and `gate --unit`.

use std::path::{Path, PathBuf};
use std::process::Command;

fn riir(dir: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    (out.status.code().unwrap(), text)
}

struct Dir(PathBuf);

impl Dir {
    fn new() -> Self {
        static NEXT: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let p = std::env::temp_dir().join(format!("riir-next-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&p).unwrap();
        Self(p)
    }
    fn write(&self, name: &str, text: &str) {
        let path = self.0.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }
    fn git(&self, args: &[&str]) {
        let ok = Command::new("git")
            .args([
                "-c",
                "user.email=t@t",
                "-c",
                "user.name=t",
                "-c",
                "commit.gpgsign=false",
            ])
            .args(args)
            .current_dir(&self.0)
            .output()
            .unwrap()
            .status
            .success();
        assert!(ok, "git {args:?}");
    }
    fn commit(&self) {
        self.git(&["add", "-A"]);
        self.git(&["commit", "-qm", "step"]);
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// `x` and `y` are leaves, `z` uses `x`.
fn project() -> Dir {
    let d = Dir::new();
    d.write("x.py", "def ex(a):\n    return a\n");
    d.write("y.py", "import requests\n\ndef why(a):\n    return a\n");
    d.write("z.py", "from x import ex\n\ndef zed():\n    return ex(1)\n");
    d.git(&["init", "-q", "."]);
    d.commit();
    d
}

fn json(dir: &Path, args: &[&str]) -> serde_json::Value {
    let mut all = vec!["next"];
    all.extend_from_slice(args);
    all.push("--json");
    let (code, text) = riir(dir, &all);
    assert_eq!(code, 0, "{text}");
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{e}: {text}"))
}

fn unit_of(v: &serde_json::Value) -> String {
    v["brief"]["unit"].as_str().unwrap_or("").to_string()
}

#[test]
fn picks_a_leaf_and_says_what_is_missing() {
    let d = project();
    let v = json(&d.0, &[]);
    let unit = unit_of(&v);
    assert!(unit == "x" || unit == "y", "{v}");
    assert_eq!(v["brief"]["skill"], "python-to-rust");
    assert!(
        v["brief"]["traps"]
            .as_array()
            .is_some_and(|t| !t.is_empty())
    );
    assert!(v["brief"]["lines"].as_u64().unwrap() > 0);
    let missing = v["missing"].to_string();
    assert!(
        missing.contains("RIIR_PLAN.md") && missing.contains("riir.toml"),
        "{missing}"
    );
    let (code, text) = riir(&d.0, &["next"]);
    assert_eq!(code, 0);
    assert!(
        text.contains("Next:") && text.contains("Missing:"),
        "{text}"
    );
}

#[test]
fn reads_the_exported_interface_and_the_crates() {
    let d = project();
    let (_, text) = riir(&d.0, &["next", "--plan", "none"]);
    // Either leaf may come first: the one that shows crates has `requests`.
    assert!(
        text.contains("def ex(a)") || (text.contains("def why(a)") && text.contains("reqwest")),
        "{text}"
    );
}

#[test]
fn follows_the_plan_the_user_edited() {
    let d = project();
    let (code, _) = riir(&d.0, &["plan", ".", "-o", "RIIR_PLAN.md"]);
    assert_eq!(code, 0);
    let plan = std::fs::read_to_string(d.0.join("RIIR_PLAN.md")).unwrap();
    // The user moves y above x.
    let mut lines: Vec<&str> = plan.lines().collect();
    let at = |lines: &[&str], id: &str| {
        lines
            .iter()
            .position(|l| l.starts_with("| [ ] | `") && l.contains(&format!("`{id}`")))
    };
    let (x, y) = (at(&lines, "x").unwrap(), at(&lines, "y").unwrap());
    lines.swap(x, y);
    std::fs::write(d.0.join("RIIR_PLAN.md"), lines.join("\n")).unwrap();
    assert_eq!(unit_of(&json(&d.0, &[])), "y");
    // Ticking x by hand makes z available, and the tick is respected.
    let ticked = std::fs::read_to_string(d.0.join("RIIR_PLAN.md"))
        .unwrap()
        .replace("| [ ] | `x` |", "| [x] | `x` |")
        .replace("| [ ] | `y` |", "| [x] | `y` |");
    std::fs::write(d.0.join("RIIR_PLAN.md"), ticked).unwrap();
    assert_eq!(unit_of(&json(&d.0, &[])), "z");
}

#[test]
fn a_small_cycle_is_one_unit() {
    let d = Dir::new();
    d.write("p.py", "import q\n\ndef pp():\n    return q.qq()\n");
    d.write("q.py", "import p\n\ndef qq():\n    return 1\n");
    d.write("r.py", "import p\n");
    d.git(&["init", "-q", "."]);
    d.commit();
    let v = json(&d.0, &[]);
    assert_eq!(unit_of(&v), "p");
    assert_eq!(v["brief"]["modules"], serde_json::json!(["p", "q"]));
}

fn contract(d: &Dir) {
    d.write(
        "riir.toml",
        "[diff]\nold = \"python3 x.py\"\nnew = \"true\"\n",
    );
    d.commit();
}

#[test]
fn pin_and_park_refuse_what_cannot_happen() {
    let d = project();
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("riir.toml is not in commit"), "{text}");
    contract(&d);
    let (code, text) = riir(&d.0, &["unit", "pin", "z"]);
    assert_ne!(code, 0);
    assert!(
        text.contains("cannot be ported yet") && text.contains("waits for x"),
        "{text}"
    );
    let (code, text) = riir(&d.0, &["unit", "pin", "nope"]);
    assert_ne!(code, 0);
    assert!(text.contains("no unit"), "{text}");
    let (code, text) = riir(&d.0, &["gate", "--unit", "x"]);
    assert_ne!(code, 0);
    assert!(text.contains("no pinned cases"), "{text}");
    assert_eq!(riir(&d.0, &["unit", "pin", "x"]).0, 0);
    assert_ne!(riir(&d.0, &["unit", "park", "x", "--reason", " "]).0, 0);
    // A name the scan does not know is refused, with the close ones.
    let (code, text) = riir(&d.0, &["unit", "park", "xx", "--reason", "typo"]);
    assert_ne!(code, 0);
    assert!(
        text.contains("no unit `xx`") && text.contains("did you mean `x`"),
        "{text}"
    );
    assert!(
        !d.0.join("riir.migrate.toml").exists()
            || !std::fs::read_to_string(d.0.join("riir.migrate.toml"))
                .unwrap()
                .contains("xx")
    );
    assert_eq!(
        riir(&d.0, &["unit", "park", "x", "--reason", "needs a decision"]).0,
        0
    );
    let (_, text) = riir(&d.0, &["gate", "--unit", "x"]);
    assert!(text.contains("is parked"), "{text}");
    // z waits for a parked unit; the leaf y goes on.
    assert_eq!(unit_of(&json(&d.0, &[])), "y");
    assert_eq!(riir(&d.0, &["unit", "unpark", "x"]).0, 0);
    assert_ne!(riir(&d.0, &["unit", "unpark", "x"]).0, 0);
}

#[test]
fn says_why_when_nothing_can_be_ported() {
    let d = project();
    for u in ["x", "y"] {
        assert_eq!(riir(&d.0, &["unit", "park", u, "--reason", "later"]).0, 0);
    }
    let (code, text) = riir(&d.0, &["next"]);
    assert_eq!(code, 0);
    assert!(
        text.contains("Nothing can be ported now") && text.contains("parked (later)"),
        "{text}"
    );
    let v = json(&d.0, &[]);
    assert!(v["brief"].is_null() && !v["nothing"].as_array().unwrap().is_empty());
}

#[test]
fn the_same_failure_climbs_to_a_fresh_context_then_split_then_park() {
    let d = project();
    contract(&d);
    assert_eq!(riir(&d.0, &["unit", "pin", "x"]).0, 0);
    let advice: Vec<String> = (0..4)
        .map(|_| {
            let (code, text) = riir(&d.0, &["gate", "--unit", "x", "--json"]);
            assert_eq!(code, 1, "{text}");
            let v: serde_json::Value = serde_json::from_str(&text).unwrap();
            assert_eq!(v["unit"]["status"], "porting");
            v["unit"]["advice"].as_str().unwrap().to_string()
        })
        .collect();
    assert!(advice[0].contains("Fix what"), "{advice:?}");
    assert!(advice[1].contains("fresh context"), "{advice:?}");
    assert!(advice[2].contains("Split"), "{advice:?}");
    assert!(advice[3].contains("Park it"), "{advice:?}");
    let (_, text) = riir(&d.0, &["next", "--resume"]);
    assert!(
        text.contains("In progress: x [porting], 4 attempt(s), the same failure 4 times")
            && text.contains("Invariants"),
        "{text}"
    );
    // The pin is frozen, and a different base is refused.
    assert_ne!(riir(&d.0, &["unit", "pin", "x"]).0, 0);
    let (_, text) = riir(&d.0, &["gate", "--unit", "x", "--base", "HEAD~1"]);
    assert!(text.contains("compares with its pin"), "{text}");
}

#[test]
fn two_runs_at_once_do_not_corrupt_the_state() {
    let d = Dir::new();
    for i in 0..8 {
        d.write(&format!("m{i}.py"), "x = 1\n");
    }
    let children: Vec<_> = (0..8)
        .map(|i| {
            Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
                .args(["unit", "park", &format!("m{i}"), "--reason", "race"])
                .current_dir(&d.0)
                .spawn()
                .unwrap()
        })
        .collect();
    for mut c in children {
        assert!(c.wait().unwrap().success());
    }
    let text = std::fs::read_to_string(d.0.join("riir.migrate.toml")).unwrap();
    for i in 0..8 {
        assert!(text.contains(&format!("[unit.m{i}]")), "{text}");
    }
    assert!(!d.0.join("riir.migrate.toml.lock").exists());
}

#[test]
fn resume_says_which_unit_passed_and_needs_a_commit() {
    let d = project();
    d.write(
        "riir.migrate.toml",
        "[unit.x]\nstatus = \"passed\"\nattempts = 1\n",
    );
    let (_, text) = riir(&d.0, &["next", "--resume"]);
    assert!(text.contains("a pass is not committed yet (x)"), "{text}");
    assert!(!text.contains("Nothing in progress.\n"), "{text}");
    assert_eq!(json(&d.0, &["--resume"])["uncommitted"][0], "x");
    d.commit();
    let (_, text) = riir(&d.0, &["next", "--resume"]);
    assert!(text.contains("Nothing in progress."), "{text}");
    assert!(!text.contains("not committed"), "{text}");
    // The record of what was ported is part of the pass.
    d.write("riir.ported.toml", "[[unit]]\nrust = \"x\"\n");
    let (_, text) = riir(&d.0, &["next", "--resume"]);
    assert!(
        text.contains("not committed yet (riir.ported.toml)"),
        "{text}"
    );
}

fn corpus_contract(d: &Dir, extra: &str) {
    d.write("cases/one.txt", "first case\n");
    d.write(
        "riir.toml",
        &format!("[diff]\nold = \"python3 x.py\"\nnew = \"true\"\ninputs = [\"cases\"{extra}]\n"),
    );
    d.commit();
}

#[test]
fn pin_refuses_cases_that_are_not_in_the_commit_and_names_them() {
    let d = project();
    corpus_contract(&d, "");
    // A case edited, and a new one: both would be pinned as the commit has them.
    d.write("cases/one.txt", "edited\n");
    d.write("cases/two.txt", "new\n");
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_ne!(code, 0, "{text}");
    assert!(
        text.contains("cases/one.txt")
            && text.contains("cases/two.txt")
            && text.contains("Commit the cases"),
        "{text}"
    );
    // A cache that a tool fills is not a case.
    d.commit();
    d.write("cases/__pycache__/m.pyc", "x");
    assert_eq!(riir(&d.0, &["unit", "pin", "x"]).0, 0);
}

#[test]
fn pin_says_when_a_case_is_ignored_and_allows_inputs_the_contract_generates() {
    let d = project();
    corpus_contract(&d, ", \"made-by-before\"");
    // The folder does not exist: something makes it on each run, and nothing is missing from the commit.
    assert_eq!(riir(&d.0, &["unit", "pin", "x"]).0, 0, "generated inputs");
    riir(&d.0, &["unit", "forget", "x"]);
    d.write(".gitignore", "cases/secret.txt\n");
    d.commit();
    d.write("cases/secret.txt", "hidden\n");
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_ne!(code, 0, "{text}");
    assert!(
        text.contains("ignored by git") && text.contains("cases/secret.txt"),
        "{text}"
    );
}

#[test]
fn pin_at_another_commit_still_needs_the_cases_to_be_in_it() {
    let d = project();
    corpus_contract(&d, "");
    let hash = String::from_utf8(
        std::process::Command::new("git")
            .args(["rev-parse", "HEAD"])
            .current_dir(&d.0)
            .output()
            .unwrap()
            .stdout,
    )
    .unwrap();
    let hash = hash.trim();
    // A case the commit does not have: pinned at HEAD it is refused, and not any less here.
    d.write("cases/two.txt", "new\n");
    let (code, text) = riir(&d.0, &["unit", "pin", "x", "--commit", hash]);
    assert_ne!(code, 0, "{text}");
    assert!(
        text.contains("not in commit") && text.contains("cases/two.txt"),
        "{text}"
    );
    std::fs::remove_file(d.0.join("cases/two.txt")).unwrap();
    assert_eq!(riir(&d.0, &["unit", "pin", "x", "--commit", hash]).0, 0);
}

/// Perl and C# are named by the scan and not read. A row in the plan is enough to work on them.
#[test]
fn a_unit_written_by_hand_is_a_unit() {
    let d = Dir::new();
    d.write("bin/convert.pl", "use strict;\nprint \"x\\n\";\n");
    d.write("lib/Util.pm", "package Util;\n1;\n");
    d.write(
        "riir.toml",
        "[diff]\nold = \"perl bin/convert.pl\"\nnew = \"true\"\n",
    );
    d.git(&["init", "-q", "."]);
    d.commit();
    // Nothing to port is not the end: it says which files it did not read, and what to write.
    let (code, text) = riir(&d.0, &["next"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("bin/convert.pl"), "{text}");
    let (code, text) = riir(&d.0, &["unit", "pin", "convert"]);
    assert_ne!(code, 0);
    assert!(text.contains("write the unit in RIIR_PLAN.md"), "{text}");
    assert_eq!(riir(&d.0, &["plan", ".", "-o", "RIIR_PLAN.md"]).0, 0);
    let read = || std::fs::read_to_string(d.0.join("RIIR_PLAN.md")).unwrap();
    assert!(read().contains("bin/convert.pl"), "{}", read());
    let row = "| [ ] | `convert` | bin/convert.pl, lib/Util.pm | 3 |";
    let by_hand = format!(
        "{}\n### Units written by hand\n\n| Done | Module | Files | Lines |\n|---|---|---|---|\n{row}\n",
        read()
    );
    d.write("RIIR_PLAN.md", &by_hand);
    let v = json(&d.0, &[]);
    assert_eq!(unit_of(&v), "convert", "{v}");
    assert_eq!(v["brief"]["files"].as_array().unwrap().len(), 2, "{v}");
    assert_eq!(v["brief"]["skill"], "other-languages-to-rust");
    d.commit();
    let (code, text) = riir(&d.0, &["unit", "pin", "convert"]);
    assert_eq!(code, 0, "{text}");
    // Another name in the plan is not another unit, to pin at other rules.
    let named = read();
    d.write("RIIR_PLAN.md", &named.replace("`convert`", "`other`"));
    let (code, text) = riir(&d.0, &["unit", "forget", "convert"]);
    assert_ne!(code, 0, "{text}");
    assert!(text.contains("under any name"), "{text}");
    d.commit();
    let (code, text) = riir(&d.0, &["unit", "pin", "other"]);
    assert_ne!(code, 0, "{text}");
    assert!(text.contains("already in convert"), "{text}");
    d.write("RIIR_PLAN.md", &named);
    // A new plan keeps it.
    assert_eq!(riir(&d.0, &["plan", ".", "-o", "RIIR_PLAN.md"]).0, 0);
    let rows = read()
        .lines()
        .filter(|l| l.starts_with("| [ ] | `convert`"))
        .count();
    assert_eq!(rows, 1, "{}", read());
    // A row whose files are not there is no unit, and that is said.
    d.write(
        "RIIR_PLAN.md",
        &read()
            .replace("bin/convert.pl, lib/Util.pm", "bin/nope.pl")
            .replace("`bin/convert.pl`, `lib/Util.pm`", "`bin/nope.pl`"),
    );
    let (_, text) = riir(&d.0, &["next"]);
    assert!(text.contains("nope.pl"), "{text}");
}

/// The scan leaves out what the contract runs to judge the port. The rows of a plan made before
/// that are not units a person wrote.
#[test]
fn an_old_row_of_a_driver_is_not_a_unit() {
    let d = Dir::new();
    let tool = "import sys\n\ndef main():\n    print(open(sys.argv[1]).read())\n\nmain()\n";
    d.write("app/tool.py", tool);
    d.write("legacy/tool.py", tool);
    d.write(
        "tools/drive.py",
        "import subprocess\nsubprocess.run(['x'])\n",
    );
    d.git(&["init", "-q", "."]);
    d.commit();
    assert_eq!(riir(&d.0, &["plan", ".", "-o", "RIIR_PLAN.md"]).0, 0);
    let read = || std::fs::read_to_string(d.0.join("RIIR_PLAN.md")).unwrap();
    assert!(read().contains("`tools/drive`"), "{}", read());
    d.write(
        "riir.toml",
        "[diff]\nold = 'python3 tools/drive.py legacy/tool.py {}'\nnew = 'true'\n[gate]\noriginal = 'legacy'\n",
    );
    d.commit();
    let v = json(&d.0, &[]);
    assert_eq!(unit_of(&v), "app/tool", "{v}");
    assert_eq!(v["counts"]["total"], 1, "{v}");
    assert_ne!(riir(&d.0, &["unit", "pin", "tools/drive"]).0, 0);
    // A new plan does not keep them either.
    assert_eq!(riir(&d.0, &["plan", ".", "-o", "RIIR_PLAN.md"]).0, 0);
    let section = "### Units written by hand";
    assert!(!read().contains(section), "{}", read());
    // A person can still say that it is work.
    let row = "| [ ] | `driver` | `tools/drive.py` |";
    let text = format!(
        "{}\n{section}\n\n| | Module | Files |\n|---|---|---|\n{row}\n",
        read()
    );
    d.write("RIIR_PLAN.md", &text);
    let v = json(&d.0, &[]);
    assert_eq!(v["counts"]["total"], 2, "{v}");
}

/// The session can end right after the question: another one has to find it.
#[test]
fn a_question_is_on_disk_until_it_is_answered() {
    let d = project();
    contract(&d);
    assert_eq!(riir(&d.0, &["unit", "pin", "x"]).0, 0);
    let ask = "Does an empty file print a header? The original prints none.";
    let (code, text) = riir(&d.0, &["unit", "ask", ask]);
    assert_eq!(code, 0, "{text}");
    let (_, text) = riir(&d.0, &["next", "--resume"]);
    assert!(text.contains("Waiting for the person"), "{text}");
    assert!(
        text.contains(&format!("1. [x] {ask}")),
        "about the current unit: {text}"
    );
    let v = json(&d.0, &["--resume"]);
    assert_eq!(v["questions"][0]["question"], ask, "{v}");
    assert_ne!(riir(&d.0, &["unit", "answer", "2", "no"]).0, 0);
    let (code, text) = riir(&d.0, &["unit", "answer", "1", "Keep it as it is"]);
    assert_eq!(code, 0, "{text}");
    let (_, text) = riir(&d.0, &["next", "--resume"]);
    assert!(!text.contains("Waiting for the person"), "{text}");
    assert!(text.contains("→ Keep it as it is"), "{text}");
    assert_ne!(riir(&d.0, &["unit", "ask", "  "]).0, 0);
    assert_ne!(riir(&d.0, &["unit", "ask", "q", "--unit", "nope"]).0, 0);
}

/// A driver that is wrong is found after the pin more often than not.
#[test]
fn a_pin_can_be_taken_back_also_after_a_port_passed() {
    let d = project();
    contract(&d);
    assert_ne!(
        riir(&d.0, &["unit", "reopen", "x", "--reason", "early"]).0,
        0
    );
    assert_eq!(riir(&d.0, &["unit", "pin", "x"]).0, 0);
    assert_ne!(riir(&d.0, &["unit", "reopen", "x", "--reason", " "]).0, 0);
    let (code, text) = riir(
        &d.0,
        &["unit", "reopen", "x", "--reason", "it printed its own path"],
    );
    assert_eq!(code, 0, "{text}");
    let (_, text) = riir(&d.0, &["next", "--resume"]);
    assert!(!text.contains("Nothing in progress."), "{text}");
    assert!(text.contains("--self-check"), "{text}");
    d.write(
        "riir.toml",
        "[diff]\nold = \"python3 -B x.py\"\nnew = \"true\"\n",
    );
    d.commit();
    assert_eq!(riir(&d.0, &["unit", "pin", "x"]).0, 0);
    // The gate shows it to whoever reviews the port.
    let (_, text) = riir(&d.0, &["gate", "--unit", "x"]);
    assert!(text.contains("it printed its own path"), "{text}");
    // A passed unit too, by a person: it is no longer passed.
    let state = std::fs::read_to_string(d.0.join("riir.migrate.toml")).unwrap();
    let passed = state
        .replace("status = \"porting\"", "status = \"passed\"")
        .replace("status = \"pinned\"", "status = \"passed\"");
    d.write("riir.migrate.toml", &passed);
    let (code, text) = riir(&d.0, &["unit", "reopen", "x", "--reason", "late"]);
    assert_eq!(code, 0, "{text}");
    let (_, text) = riir(&d.0, &["next"]);
    assert!(
        text.contains("Reopened, to be pinned and gated again: x (late)"),
        "{text}"
    );
}

#[test]
fn what_the_contract_takes_out_of_the_work_is_said() {
    let d = project();
    d.write(
        "riir.toml",
        "[diff]\nold = \"python3 z.py {}\"\nnew = \"x {}\"\ninputs = [\"y.py\"]\n",
    );
    let (_, text) = riir(&d.0, &["next"]);
    assert!(text.contains("not counted as work: y.py"), "{text}");
}

#[test]
fn units_by_hand_do_not_end_the_work_early_nor_leave_the_project() {
    let d = Dir::new();
    d.write("bin/a.pl", "print 1;\n");
    d.write("bin/b.pl", "print 2;\n");
    d.git(&["init", "-q", "."]);
    d.commit();
    let plan = |row: &str| {
        d.write(
            "RIIR_PLAN.md",
            &format!("### Units written by hand\n\n| | Module | Files |\n|---|---|---|\n{row}\n"),
        );
        riir(&d.0, &["next"]).1
    };
    let text = plan("| [x] | `a` | `bin/a.pl` |");
    assert!(
        text.contains("not all of the project is in a unit"),
        "{text}"
    );
    assert!(!text.contains("Nothing is left"), "{text}");
    let text = plan("| [x] | `a` | `bin/a.pl`<br>`bin/b.pl` |");
    assert!(text.contains("Nothing is left"), "{text}");
    let outside = d.0.with_extension("outside.pl");
    std::fs::write(&outside, "print 3;\n").unwrap();
    let name = outside.file_name().unwrap().to_string_lossy().into_owned();
    for file in [format!("../{name}"), outside.display().to_string()] {
        let text = plan(&format!("| [ ] | `o` | `{file}` |"));
        assert!(text.contains("outside the project"), "{text}");
    }
    let _ = std::fs::remove_file(outside);
}

#[test]
fn the_badge_says_how_much_is_ported_and_how_the_last_run_went() {
    let d = project();
    let (code, text) = riir(&d.0, &["status", "--badge", "port.svg"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("![rust port: 0/3 ported](port.svg)"),
        "{text}"
    );
    d.write("RIIR_PLAN.md", "- [x] `x` (x.py)\n");
    let run = |matched: usize, failed: usize| {
        format!(
            "{{\"time\":1767052800,\"commit\":\"abc1234\",\"total\":4,\"matched\":{matched},\"accepted\":0,\"failed\":{failed},\"speedup\":null,\"speed\":null}}\n"
        )
    };
    d.write(".riir/history.jsonl", &run(4, 0));
    let (_, text) = riir(&d.0, &["status", "--badge", "port.svg"]);
    assert!(text.contains("ported · parity 4/4]"), "{text}");
    let svg = std::fs::read_to_string(d.0.join("port.svg")).unwrap();
    assert!(
        svg.contains("<title>") && svg.contains("2025-12-30 at abc1234"),
        "{svg}"
    );
    // What a person accepted breaks no parity, and the badge says how much it is.
    let accepted = run(3, 0).replace("\"accepted\":0", "\"accepted\":1");
    d.write(".riir/history.jsonl", &accepted);
    let (_, text) = riir(&d.0, &["status", "--badge", "port.svg"]);
    assert!(text.contains("parity 4/4, 1 accepted]"), "{text}");
    // The last one had another port in its place: it says nothing of this one.
    let other = run(4, 0).replace("\"speed\":", "\"replaced\":[\"new\"],\"speed\":");
    d.write(".riir/history.jsonl", &(run(4, 0) + &run(3, 1) + &other));
    let (_, text) = riir(&d.0, &["status", "--badge", "port.svg"]);
    assert!(text.contains("1 of 4 differ"), "{text}");
}

#[test]
fn an_empty_module_is_not_offered_and_nothing_waits_for_it() {
    let d = Dir::new();
    d.write("pkg/__init__.py", "");
    d.write(
        "pkg/a.py",
        "from pkg import b\n\ndef a():\n    return b.b()\n",
    );
    d.write("pkg/b.py", "import pkg\n\ndef b():\n    return 1\n");
    let (code, out) = riir(&d.0, &["next", "--json"]);
    assert_eq!(code, 0, "{out}");
    let v: serde_json::Value = serde_json::from_str(&out).unwrap();
    assert_eq!(v["counts"]["total"], 2, "{out}");
    assert_eq!(v["counts"]["done_elsewhere"], 0, "{out}");
    assert_eq!(v["brief"]["unit"], "pkg/b", "{out}");
    assert_eq!(v["brief"]["depends_on"], serde_json::json!([]), "{out}");
}
