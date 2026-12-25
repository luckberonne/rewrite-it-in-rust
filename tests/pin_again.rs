//! End-to-end: `unit pin` of what has a pin already.

use std::path::{Path, PathBuf};
use std::process::Command;

fn riir(dir: &Path, args: &[&str]) -> (i32, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("CARGO_TARGET_DIR")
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
            format!(
                "{}{SECOND}",
                FIRST.replace("[\"cases\"]\n", "[\"cases\"]\ninputs_read_only = true\n")
            ),
            "inputs_read_only",
        ),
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
    refused(&d, &["x"], "a.txt was edited since the base");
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

/// Pin again, which is refused with `why` and leaves the state as it was.
fn refused_after(d: &Dir, change: impl FnOnce(&Dir), why: &str) {
    change(d);
    d.commit();
    refused(d, &["x"], why);
}

/// `x` pinned in a project that has Rust with two tests.
fn pinned_with_tests() -> Dir {
    let d = pinned();
    d.write(
        "Cargo.toml",
        "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
    );
    d.write("src/lib.rs", "pub fn two() -> u8 {\n    2\n}\n");
    d.write("tests/t.rs", &format!("{ONE_TEST}{OTHER_TEST}"));
    d.write(".gitignore", "target/\n");
    d.commit();
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_eq!(code, 0, "{text}");
    d
}

const ONE_TEST: &str = "#[test]\nfn adds() {\n    assert_eq!(p::two(), 2);\n}\n";
const OTHER_TEST: &str = "#[test]\nfn stays() {\n    assert_eq!(p::two() + 1, 3);\n}\n";

#[test]
fn a_build_rule_added_after_the_pin_is_refused() {
    let d = pinned_with_tests();
    refused_after(
        &d,
        |d| d.write("build.rs", "fn main() {}\n"),
        "build.rs did not exist",
    );
}

#[test]
fn a_test_removed_after_the_pin_is_refused() {
    let d = pinned_with_tests();
    refused_after(&d, |d| d.write("tests/t.rs", ONE_TEST), "test stays");
}

#[test]
fn a_test_ignored_after_the_pin_is_refused() {
    let d = pinned_with_tests();
    let ignored = OTHER_TEST.replace("#[test]", "#[test]\n#[ignore]");
    refused_after(
        &d,
        |d| d.write("tests/t.rs", &format!("{ONE_TEST}{ignored}")),
        "ignored",
    );
}

#[test]
fn a_lint_allowed_after_the_pin_is_refused() {
    let d = pinned_with_tests();
    refused_after(
        &d,
        |d| {
            d.write(
                "src/lib.rs",
                "#![allow(warnings)]\npub fn two() -> u8 {\n    2\n}\n",
            )
        },
        "allow",
    );
}

/// The test that is added says what the port has to do, and no port is there yet.
#[test]
fn a_pin_with_more_tests_is_taken_again_even_if_one_fails() {
    let d = pinned_with_tests();
    d.write(
        "tests/u.rs",
        "#[test]\nfn not_ported_yet() {\n    assert_eq!(p::two(), 3);\n}\n",
    );
    d.commit();
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("again"), "{text}");
}

#[test]
fn a_case_file_that_git_was_told_not_to_look_at_is_judged_as_committed() {
    for flag in ["--assume-unchanged", "--skip-worktree"] {
        let d = pinned();
        d.write("cases/a", "");
        d.commit();
        d.git(&["update-index", flag, "cases/a"]);
        d.write("cases/a", "a\n");
        refused(&d, &["x"], "`cases/a` differs from the commit");
        // And `guard` says so by itself, though the disk is what the pin had.
        let (code, text) = riir(&d.0, &["guard", "--base", "HEAD"]);
        assert_eq!(code, 1, "{flag}: {text}");
        assert!(text.contains("hidden from git"), "{flag}: {text}");
    }
}

#[test]
fn a_file_that_is_in_no_commit_stops_a_second_pin() {
    let d = pinned();
    d.write(".gitignore", "extra.rs\n");
    d.git(&["add", ".gitignore"]);
    d.git(&["commit", "-qm", "ignore"]);
    d.write("extra.rs", "\n");
    refused(&d, &["x"], "in no commit");
}

/// `x` pinned with a driver that imports a module, and a generator.
fn pinned_with_driver() -> Dir {
    let d = pinned();
    d.write("drv.py", "import helper\nprint(helper.same(1))\n");
    d.write("helper.py", "def same(a):\n    return a\n");
    d.write("gen.py", "print(1)\n");
    let contract = FIRST.replace("x.py", "drv.py");
    d.write(
        "riir.toml",
        &format!("{contract}{SECOND}\n[diff.fuzz]\ngenerator = \"python3 gen.py\"\n"),
    );
    d.commit();
    assert_eq!(
        riir(&d.0, &["unit", "reopen", "x", "--reason", "driver"]).0,
        0
    );
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_eq!(code, 0, "{text}");
    d
}

#[test]
fn a_driver_a_module_of_it_or_a_generator_that_changed_is_refused() {
    for file in ["drv.py", "helper.py", "gen.py"] {
        let d = pinned_with_driver();
        let pin = head(&d);
        d.write(file, "print('')\n");
        let (code, text) = riir(&d.0, &["guard", "--base", &pin]);
        assert_eq!(code, 1, "{file}: {text}");
        assert!(text.contains(file), "{file}: {text}");
        d.commit();
        refused(&d, &["x"], file);
    }
}

#[test]
fn another_name_over_the_same_files_is_held_to_the_pin() {
    let d = pinned();
    d.write(
        "RIIR_PLAN.md",
        "# Plan\n\n## Units written by hand\n\n| | Unit | Files |\n|---|---|---|\n| [ ] | `z` | `x.py` |\n",
    );
    d.write("riir.toml", FIRST);
    d.commit();
    refused(&d, &["z"], "");
}

/// `guard` judges the new side's driver too, and it is a file of the port's: the way out of a
/// change to it is not to throw it away.
#[test]
fn a_changed_driver_of_the_new_side_is_not_to_be_thrown_away() {
    let d = pinned();
    d.write("new_driver.py", "print(1)\n");
    let contract = FIRST.replace("true {}", "python3 -B new_driver.py {}");
    d.write("riir.toml", &format!("{contract}{SECOND}"));
    d.commit();
    let pin = head(&d);
    d.write("new_driver.py", "print(2)\n");
    let (code, text) = riir(&d.0, &["gate", "--base", &pin, "--json"]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("keep `new_driver.py`"), "{text}");
    assert!(!text.contains("-- new_driver.py"), "{text}");
}

#[test]
fn a_unit_pinned_on_less_than_another_was_is_told() {
    let d = pinned();
    d.write("riir.toml", FIRST);
    d.commit();
    let (code, text) = riir(&d.0, &["unit", "pin", "y"]);
    assert_eq!(code, 0, "{text}");
    assert!(
        text.contains("Weaker than at the newest pin of another unit"),
        "{text}"
    );
    assert!(text.contains("since x at"), "{text}");
}

#[test]
fn a_second_pin_is_not_asked_about_as_one_moved_by_hand() {
    let d = pinned();
    d.commit();
    d.write(
        "riir.toml",
        &format!("{FIRST}{SECOND}\n[[diff.case]]\nname = \"three\"\nargs = \"3\"\n"),
    );
    d.commit();
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_eq!(code, 0, "{text}");
    let (_, text) = riir(&d.0, &["gate", "--unit", "x", "--json"]);
    assert!(text.contains("\"checks\""), "{text}");
    assert!(!text.contains("moved by hand"), "{text}");
}

/// `x` pinned with a member of the workspace, a path dependency that it excludes, and one that
/// only the excluded one names.
fn pinned_with_crates() -> Dir {
    let d = pinned_with_tests();
    let package = |name: &str, more: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n{more}")
    };
    d.write(
        "Cargo.toml",
        &package(
            "p",
            "\n[dependencies]\ncore-part = { path = \"core\" }\nout = { path = \"out\" }\n\n[workspace]\nexclude = [\"out\", \"deep\"]\n",
        ),
    );
    d.write("core/Cargo.toml", &package("core-part", ""));
    d.write("core/src/lib.rs", "");
    d.write(
        "out/Cargo.toml",
        &package("out", "\n[dependencies]\ndeep = { path = \"../deep\" }\n"),
    );
    d.write("out/src/lib.rs", "");
    d.write("deep/Cargo.toml", &package("deep", ""));
    d.write("deep/src/lib.rs", "");
    d.commit();
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_eq!(code, 0, "{text}");
    d
}

#[test]
fn a_build_rule_of_any_crate_of_the_port_is_refused() {
    let d = pinned_with_crates();
    let pin = head(&d);
    for file in [
        "core/build.rs",
        "core/clippy.toml",
        "out/build.rs",
        "deep/.clippy.toml",
    ] {
        d.write(file, "fn main() {}\n");
        let (code, text) = riir(&d.0, &["gate", "--base", &pin, "--json"]);
        assert_eq!(code, 1, "{file}: {text}");
        assert!(
            text.contains(&format!("{file} did not exist")),
            "{file}: {text}"
        );
        std::fs::remove_file(d.0.join(file)).unwrap();
    }
    // A build script by another name.
    let manifest = std::fs::read_to_string(d.0.join("core/Cargo.toml")).unwrap();
    d.write(
        "core/Cargo.toml",
        &manifest.replace("edition", "build = \"gen.rs\"\nedition"),
    );
    d.write("core/gen.rs", "fn main() {}\n");
    let (_, text) = riir(&d.0, &["gate", "--base", &pin, "--json"]);
    assert!(text.contains("core/gen.rs did not exist"), "{text}");
}

/// Notes judge nothing: a pin that only they separate from the last one was moved for no reason.
#[test]
fn a_pin_moved_over_notes_alone_is_asked_about() {
    let d = pinned();
    d.commit();
    d.write("NOTES.md", "a note\n");
    d.commit();
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_eq!(code, 0, "{text}");
    let (_, text) = riir(&d.0, &["gate", "--unit", "x", "--json"]);
    assert!(text.contains("moved by hand"), "{text}");
}

/// A new corpus file judges, so the pin that takes it in had a reason.
#[test]
fn a_second_pin_for_a_new_case_file_is_not_asked_about() {
    let d = pinned();
    d.commit();
    d.write("cases/b", "b\n");
    d.commit();
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_eq!(code, 0, "{text}");
    let (_, text) = riir(&d.0, &["gate", "--unit", "x", "--json"]);
    assert!(!text.contains("moved by hand"), "{text}");
}

/// Clippy reads the file in the first folder above a crate that has one.
#[test]
fn a_clippy_file_above_a_crate_is_refused() {
    let d = pinned_with_tests();
    let package = |name: &str| {
        format!("[package]\nname = \"{name}\"\nversion = \"0.1.0\"\nedition = \"2021\"\n")
    };
    d.write(
        "Cargo.toml",
        &format!(
            "{}\n[dependencies]\ncore-part = {{ path = \"crates/more/core\" }}\n\n[workspace]\n",
            package("p")
        ),
    );
    d.write("crates/more/core/Cargo.toml", &package("core-part"));
    d.write("crates/more/core/src/lib.rs", "");
    d.commit();
    let (code, text) = riir(&d.0, &["unit", "pin", "x"]);
    assert_eq!(code, 0, "{text}");
    let pin = head(&d);
    for file in ["crates/clippy.toml", "crates/more/.clippy.toml"] {
        d.write(file, "too-many-arguments-threshold = 99\n");
        let (code, text) = riir(&d.0, &["gate", "--base", &pin, "--json"]);
        assert_eq!(code, 1, "{file}: {text}");
        assert!(
            text.contains(&format!("{file} did not exist")),
            "{file}: {text}"
        );
        std::fs::remove_file(d.0.join(file)).unwrap();
    }
}

/// A crate that only `[patch]` names, outside the workspace.
#[test]
fn a_build_script_of_a_patched_crate_is_refused() {
    let d = pinned();
    d.write(
        "Cargo.toml",
        "[package]\nname = \"p\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[patch.crates-io]\npatched = { path = \"patched\" }\n\n[workspace]\nexclude = [\"patched\"]\n",
    );
    d.write("src/lib.rs", "");
    d.write(
        "patched/Cargo.toml",
        "[package]\nname = \"patched\"\nversion = \"0.1.0\"\n",
    );
    d.write("patched/src/lib.rs", "");
    d.commit();
    let pin = head(&d);
    d.write("patched/build.rs", "fn main() {}\n");
    let (code, text) = riir(&d.0, &["gate", "--base", &pin, "--json"]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("patched/build.rs did not exist"), "{text}");
}
