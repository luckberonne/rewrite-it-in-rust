//! A unit that passed is not a unit the program uses. What `gate --unit` and `next` say about it,
//! the ways a port is connected, pinning a reopened unit after others passed, and what a cut
//! context finds.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Project {
    fn new(name: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("riir-used-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let p = Self(dir);
        p.git(&["init", "-q", "-b", "main"]);
        p
    }

    fn write(&self, rel: &str, text: &str) {
        let path = self.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn read(&self, rel: &str) -> String {
        std::fs::read_to_string(self.0.join(rel)).unwrap()
    }

    fn git(&self, args: &[&str]) {
        let ok = Command::new("git")
            .args(["-c", "user.name=t", "-c", "user.email=t@t"])
            .args(["-c", "commit.gpgsign=false"])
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
        self.git(&["commit", "-q", "--allow-empty", "-m", "c"]);
    }

    fn riir(&self, args: &[&str]) -> (i32, String) {
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(args)
            .current_dir(&self.0)
            .env("NO_COLOR", "1")
            .env_remove("CARGO_TARGET_DIR")
            .output()
            .unwrap();
        let text = [out.stdout, out.stderr].concat();
        (
            out.status.code().unwrap(),
            String::from_utf8_lossy(&text).into_owned(),
        )
    }

    fn ok(&self, args: &[&str]) -> String {
        let (code, text) = self.riir(args);
        assert_eq!(code, 0, "{args:?}: {text}");
        text
    }

    fn next(&self) -> Value {
        serde_json::from_str(&self.ok(&["next", "--json"])).unwrap()
    }

    fn not_in_use(&self) -> Vec<String> {
        self.next()["not_in_use"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| u["unit"].as_str().unwrap().to_string())
            .collect()
    }

    /// Pin the unit and write it down as passed, as `gate --unit` does.
    fn passed(&self, unit: &str) {
        self.ok(&["unit", "pin", unit]);
        let state = self.read("riir.migrate.toml");
        self.write(
            "riir.migrate.toml",
            &state.replace("status = \"pinned\"", "status = \"passed\""),
        );
    }
}

const CONTRACT: &str =
    "[diff]\nold = \"python3 drivers/main.py {}\"\nnew = \"./target/release/drv {}\"\n";

/// A library: `app` uses `leaf` and `other`, and a driver runs them.
fn library(name: &str) -> Project {
    let p = Project::new(name);
    p.write("lib/__init__.py", "");
    p.write("lib/leaf.py", "def one(x):\n    return x + 1\n");
    p.write("lib/other.py", "def two(x):\n    return x + 2\n");
    p.write(
        "lib/app.py",
        "from lib import leaf\nfrom lib import other\n\ndef run(x):\n    return leaf.one(other.two(x))\n",
    );
    p.write("drivers/main.py", "from lib import app\n");
    p.write("riir.toml", CONTRACT);
    p.commit();
    p
}

#[test]
fn passed_is_in_use_when_the_unit_or_its_caller_changed() {
    let p = library("lib");
    p.passed("lib/leaf");
    assert_eq!(p.not_in_use(), ["lib/leaf"]);
    let text = p.ok(&["next"]);
    assert!(text.contains("1 of them not in use yet"), "{text}");
    assert!(text.contains("connect = \"each\""), "{text}");
    assert!(p.ok(&["plan", "."]).contains("Passed, not in use yet (1)"));
    // A comment is no wiring.
    p.write("lib/leaf.py", "# soon\ndef one(x):\n    return x + 1\n");
    assert_eq!(p.not_in_use(), ["lib/leaf"]);
    // The caller takes it from somewhere else.
    let app = p
        .read("lib/app.py")
        .replace("from lib import leaf", "from _rs import leaf");
    p.write("lib/app.py", &app);
    assert_eq!(p.not_in_use(), Vec::<String>::new());
    p.git(&["checkout", "-q", "lib"]);
    p.write("lib/leaf.py", "from _rs import one\n");
    assert_eq!(p.not_in_use(), Vec::<String>::new());
}

#[test]
fn everything_ported_is_not_said_while_a_unit_is_not_in_use() {
    let p = library("all");
    for unit in ["lib/__init__", "lib/leaf", "lib/other", "lib/app"] {
        if p.ok(&["next"]).contains(unit) {
            p.passed(unit);
        }
    }
    let text = p.ok(&["next"]);
    assert!(!text.contains("Nothing is left"), "{text}");
    assert!(text.contains("not in use yet"), "{text}");
}

#[test]
fn c_behind_the_c_abi_is_in_use_when_the_build_drops_the_file() {
    let p = Project::new("c");
    p.write("hex.c", "int hex(int x) {\n    return x;\n}\n");
    p.write(
        "main.c",
        "#include \"hex.h\"\nint main(void) {\n    return hex(0);\n}\n",
    );
    p.write("hex.h", "int hex(int x);\n");
    p.write(
        "Makefile",
        "tool: main.o hex.o\n\tcc -o tool main.o hex.o\n",
    );
    p.write(
        "riir.toml",
        "[diff]\nold = \"./tool {}\"\nnew = \"./tool {}\"\n",
    );
    p.commit();
    let unit = p.next()["brief"]["unit"].as_str().unwrap().to_string();
    p.passed(&unit);
    assert_eq!(p.not_in_use(), [unit]);
    p.write(
        "Makefile",
        "tool: main.o\n\tcargo build --release\n\tcc -o tool main.o target/release/libhex.a\n",
    );
    assert_eq!(p.not_in_use(), Vec::<String>::new());
}

#[test]
fn a_whole_program_and_a_unit_written_by_hand() {
    let p = Project::new("whole");
    p.write("tool.pl", "print 1;\n");
    p.write("other.pl", "print 2;\n");
    p.write(
        "riir.toml",
        "[diff]\nold = \"perl tool.pl {}\"\nnew = \"x {}\"\n",
    );
    p.write(
        "RIIR_PLAN.md",
        "### Units written by hand\n\n| | Module | Files |\n|---|---|---|\n| [ ] | `other` | `other.pl` |\n| [ ] | `tool` | `tool.pl` |\n",
    );
    p.commit();
    p.passed("other");
    p.passed("tool");
    // `tool` is what `old` runs; nobody reads what would use `other`.
    assert_eq!(p.not_in_use(), ["other"]);
}

#[test]
fn a_reopened_unit_is_pinned_again_after_others_passed_but_not_with_weaker_rules() {
    let p = library("repin");
    let cases = "[[diff.case]]\nname = \"leaf\"\nargs = \"1\"\n";
    p.write("riir.toml", &format!("{CONTRACT}{cases}"));
    p.commit();
    p.passed("lib/leaf");
    p.commit();
    let cases = format!("{cases}[[diff.case]]\nname = \"other\"\nargs = \"2\"\n");
    p.write("riir.toml", &format!("{CONTRACT}{cases}"));
    p.commit();
    p.ok(&["unit", "pin", "lib/other"]);
    p.commit();
    p.ok(&["unit", "reopen", "lib/other", "--reason", "wrong case"]);
    // Weaker for the unit that passed.
    let weaker = format!("{CONTRACT}float_tolerance = 0.5\n{cases}");
    p.write("riir.toml", &weaker);
    p.commit();
    let (code, text) = p.riir(&["unit", "pin", "lib/other"]);
    assert!(code != 0 && text.contains("float_tolerance"), "{text}");
    // The wiring of its own port is a new module it imports, not a reason to refuse.
    p.write("lib/loader.py", "");
    p.write("lib/other.py", "from lib import loader\n");
    // Its own case changes, and the shared one does not.
    let own = format!("{CONTRACT}{cases}").replace("args = \"2\"", "args = \"3\"");
    p.write("riir.toml", &own);
    p.commit();
    p.ok(&["unit", "pin", "lib/other"]);
    p.commit();
    // The other unit's case is not this one's to change.
    p.ok(&["unit", "reopen", "lib/other", "--reason", "again"]);
    p.write("riir.toml", &own.replace("args = \"1\"", "args = \"9\""));
    p.commit();
    let (code, text) = p.riir(&["unit", "pin", "lib/other"]);
    assert!(code != 0 && text.contains("case `leaf`"), "{text}");
}

#[test]
fn what_changed_before_the_newest_pass_does_not_hold_up_a_reopen() {
    let p = library("grown");
    let case = "[[diff.case]]\nname = \"a\"\nargs = \"1\"\n";
    p.write("riir.toml", &format!("{CONTRACT}{case}"));
    p.commit();
    p.passed("lib/leaf");
    p.commit();
    // The command grew into a dispatcher for the second unit, which passed with it.
    let grown = format!("{}{case}", CONTRACT.replace("main.py", "all.py"));
    p.write("riir.toml", &grown);
    p.commit();
    p.passed("lib/other");
    p.commit();
    p.ok(&["unit", "pin", "lib/app"]);
    p.commit();
    p.ok(&["unit", "reopen", "lib/app", "--reason", "driver"]);
    p.commit();
    p.ok(&["unit", "pin", "lib/app"]);
}

#[test]
fn what_only_a_driver_reaches_is_not_work() {
    let p = library("drivers");
    p.write("legacy/app.py", "");
    p.write(
        "riir.toml",
        &format!("{CONTRACT}[gate]\noriginal = \"legacy\"\n"),
    );
    p.write(
        "drivers/main.py",
        "import runpy\nrunpy.run_path('leaf_drv.py')\n",
    );
    p.write("drivers/leaf_drv.py", "from lib import app\n");
    let text = p.ok(&["next"]);
    assert!(text.contains("drivers/leaf_drv.py"), "{text}");
    assert!(!text.contains("Next: drivers"), "{text}");
}

#[test]
fn a_cut_context_is_told_what_is_not_committed() {
    let p = library("cut");
    p.write("drivers/new_drv.py", "print()\n");
    let text = p.ok(&["next", "--resume"]);
    assert!(
        text.contains("Not committed yet (`git status`): `drivers/new_drv.py`"),
        "{text}"
    );
    p.commit();
    p.ok(&["unit", "pin", "lib/leaf"]);
    p.write("src/leaf.rs", "");
    let text = p.ok(&["next", "--resume"]);
    assert!(text.contains("`src/leaf.rs`"), "{text}");
    // A missing file is missing; what else there is to say is a note.
    assert!(text.contains("Missing: no ./RIIR_PLAN.md"), "{text}");
    assert!(!text.contains("Missing: riir.toml names"), "{text}");
}

#[test]
fn the_gate_says_it_and_fails_when_the_contract_connects_each_unit() {
    if Command::new("python3").arg("--version").output().is_err() {
        return;
    }
    let p = Project::new("gate");
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cheat");
    for rel in [
        "Cargo.toml",
        "riir.toml",
        "legacy/tool.py",
        "tests/it.rs",
        "corpus/a.txt",
        "corpus/b.txt",
        "corpus/c.txt",
    ] {
        p.write(rel, &std::fs::read_to_string(fixture.join(rel)).unwrap());
    }
    let contract = p.read("riir.toml") + "original_tests = \"echo '1 passed in 0.1s'\"\n";
    p.write("riir.toml", &contract);
    p.write(".gitignore", "target/\n");
    p.write("app/calc.py", "def calc(x):\n    return x\n");
    p.write("app/run.py", "from app import calc\n");
    p.write("src/main.rs", "fn main() {}\n");
    p.commit();
    p.ok(&["unit", "pin", "app/calc"]);
    p.write(
        "src/main.rs",
        &std::fs::read_to_string(fixture.join("port.rs")).unwrap(),
    );

    let pinned = p.read("riir.migrate.toml");
    let (code, text) = p.riir(&["gate", "--unit", "app/calc"]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("NOT IN USE:"), "{text}");
    assert!(text.contains("they say nothing of app/calc"), "{text}");
    assert!(p.read("riir.migrate.toml").contains("in_use = false"));

    p.write("riir.migrate.toml", &pinned);
    let each = format!("{contract}connect = \"each\"\n");
    p.write("riir.toml", &each);
    let (code, text) = p.riir(&["gate", "--unit", "app/calc"]);
    assert!(code == 1 && text.contains("FAIL        in_use"), "{text}");

    p.write("app/calc.py", "from _rs import calc\n");
    let (code, text) = p.riir(&["gate", "--unit", "app/calc"]);
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("NOT IN USE"), "{text}");
}
