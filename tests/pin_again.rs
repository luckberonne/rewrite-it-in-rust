//! End-to-end: `unit pin` of what has a pin already.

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
        let p = std::env::temp_dir().join(format!("riir-again-{}-{n}", std::process::id()));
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

const FIRST: &str = "[diff]\nold = \"python3 -B x.py {}\"\nnew = \"true {}\"\ninputs = [\"cases\"]\n\n[[diff.case]]\nname = \"one\"\nargs = \"1\"\n";
const SECOND: &str = "\n[[diff.case]]\nname = \"two\"\nargs = \"2\"\n";

/// `x` pinned with two cases.
fn pinned() -> Dir {
    let d = Dir::new();
    d.write("x.py", "def ex(a):\n    return a\n");
    d.write("y.py", "def why(a):\n    return a\n");
    d.write("cases/a", "a\n");
    d.write("riir.toml", &format!("{FIRST}{SECOND}"));
    d.git(&["init", "-q", "."]);
    d.commit();
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("again"), "{text}");
    d
}

fn head(d: &Dir) -> String {
    let out = Command::new("git")
        .args(["rev-parse", "HEAD"])
        .current_dir(&d.0)
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn state(d: &Dir) -> String {
    std::fs::read_to_string(d.0.join("riir.migrate.toml")).unwrap()
}

/// The pin is refused, the state is as it was, and the way through a person is named.
fn refused(d: &Dir, args: &[&str], why: &str) {
    let before = state(d);
    let mut all = vec!["unit", "pin"];
    all.extend_from_slice(args);
    let (code, text) = riir(&d.0, &all);
    assert_ne!(code, 0, "{text}");
    assert!(text.contains(why), "{why}: {text}");
    assert_eq!(state(d), before);
}

#[test]
fn a_pin_that_adds_cases_is_taken_again() {
    let d = pinned();
    d.write(
        "riir.toml",
        &format!("{FIRST}{SECOND}\n[[diff.case]]\nname = \"three\"\nargs = \"3\"\n"),
    );
    d.write("cases/b", "b\n");
    d.commit();
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("again: the contract is no weaker"), "{text}");
    assert!(state(&d).contains(&head(&d)), "{}", state(&d));
}

#[test]
fn a_weaker_contract_does_not_replace_the_pin() {
    for (weak, why) in [
        (FIRST.to_string(), "two"),
        (
            format!("{FIRST}{SECOND}\n[[diff.replace]]\npattern = \".\"\nwith = \"\"\n"),
            "replace",
        ),
    ] {
        let d = pinned();
        d.write("riir.toml", &weak);
        d.commit();
        refused(&d, &["x"], why);
        refused(&d, &["x"], "cargo riir unit reopen x");
        // Nor after putting the unit aside and back.
        assert_eq!(riir(&d.0, &["unit", "park", "x", "--reason", "r"]).0, 0);
        refused(&d, &["x"], "parked");
        assert_eq!(riir(&d.0, &["unit", "unpark", "x"]).0, 0);
        refused(&d, &["x"], why);
        assert_ne!(riir(&d.0, &["unit", "forget", "x"]).0, 0);
    }
}

#[test]
fn a_case_with_other_content_is_not_pinned_over_the_old_one() {
    let d = pinned();
    d.write("cases/a", "\n");
    d.commit();
    refused(&d, &["x"], "cases");
}

#[test]
fn a_changed_original_is_not_pinned_over_the_old_one() {
    let d = pinned();
    d.write("original/a.txt", "a\n");
    d.write(
        "riir.toml",
        &format!("{FIRST}{SECOND}\n[gate]\noriginal = \"original\"\n"),
    );
    d.commit();
    // Naming the original is a change that only a person can judge: take the pin with it.
    assert_eq!(
        riir(&d.0, &["unit", "reopen", "x", "--reason", "frozen"]).0,
        0
    );
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_eq!(code, 0, "{text}");
    d.write("original/a.txt", "b\n");
    d.commit();
    refused(&d, &["x"], "the original");
}

#[test]
fn what_is_compared_is_what_is_pinned() {
    let d = pinned();
    let pin = head(&d);
    d.write("riir.toml", FIRST);
    d.commit();
    let weak = head(&d);
    // The disk has the strong contract, the commit to pin the weak one.
    d.write("riir.toml", &format!("{FIRST}{SECOND}"));
    refused(&d, &["x", "--commit", &weak], "pin at HEAD");
    d.git(&["update-index", "--assume-unchanged", "riir.toml"]);
    refused(&d, &["x", "--commit", &weak], "pin at HEAD");
    d.git(&["update-index", "--no-assume-unchanged", "riir.toml"]);
    d.commit();
    refused(&d, &["x", "--commit", &pin], "pin at HEAD");
}

/// A branch without the pin would be compared where it left it, which may be anywhere.
#[test]
fn a_history_without_the_pin_is_no_way_round() {
    let d = pinned();
    d.git(&["checkout", "-q", "--orphan", "other"]);
    d.write("riir.toml", FIRST);
    d.commit();
    refused(&d, &["x"], "two");
}

#[test]
fn after_a_person_takes_the_pin_back_the_weaker_contract_is_pinned() {
    let d = pinned();
    d.write("riir.toml", FIRST);
    d.commit();
    refused(&d, &["x"], "two");
    let (code, text) = riir(&d.0, &["unit", "reopen", "x", "--reason", "two was wrong"]);
    assert_eq!(code, 0, "{text}");
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_eq!(code, 0, "{text}");
}

#[test]
fn another_name_for_the_files_of_a_passed_unit_is_held_to_its_pin() {
    let d = pinned();
    d.write("conv.pl", "print 1;\n");
    let row = |name: &str| {
        format!(
            "### Units written by hand\n\n| Done | Module | Files | Lines |\n|---|---|---|---|\n| [ ] | `{name}` | conv.pl | 1 |\n"
        )
    };
    d.write("RIIR_PLAN.md", &row("convert"));
    d.commit();
    let (code, text) = riir(&d.0, &["unit", "pin", "convert"]);
    assert_eq!(code, 0, "{text}");
    d.write(
        "riir.migrate.toml",
        &state(&d).replace("status = \"pinned\"", "status = \"passed\""),
    );
    d.write("riir.toml", FIRST);
    d.write("RIIR_PLAN.md", &row("other"));
    d.commit();
    let (code, text) = riir(&d.0, &["unit", "pin", "other"]);
    println!("{text}");
    assert_ne!(code, 0, "{text}");
}
