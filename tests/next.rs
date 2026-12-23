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
