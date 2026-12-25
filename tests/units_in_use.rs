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
        let at = [format!("[unit.{unit}]"), format!("[unit.\"{unit}\"]")]
            .iter()
            .find_map(|head| state.find(head.as_str()))
            .unwrap_or_else(|| panic!("{unit}: {state}"));
        let (before, own) = state.split_at(at);
        let own = own.replacen("status = \"pinned\"", "status = \"passed\"", 1);
        self.write("riir.migrate.toml", &format!("{before}{own}"));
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
    p.write("Cargo.toml", "[package]\nname = \"_rs\"\n");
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
    // A command rewritten whole has a way to say so.
    assert!(text.contains("--whole"), "{text}");
    assert!(p.read("riir.migrate.toml").contains("in_use = false"));

    p.write("riir.migrate.toml", &pinned);
    let each = format!("{contract}connect = \"each\"\n");
    p.write("riir.toml", &each);
    let (code, text) = p.riir(&["gate", "--unit", "app/calc"]);
    assert!(code == 1 && text.contains("FAIL        in_use"), "{text}");
    let report = p.riir(&["gate", "--unit", "app/calc", "--json"]).1;
    for way in [
        "connect = \\\"end\\\"",
        "[[gate.skip]] check = \\\"in_use\\\"",
    ] {
        assert!(report.contains(way), "{way}: {report}");
    }

    p.write("app/calc.py", "from port import calc\n");
    let (code, text) = p.riir(&["gate", "--unit", "app/calc"]);
    assert_eq!(code, 0, "{text}");
    assert!(!text.contains("NOT IN USE"), "{text}");
}

#[test]
fn an_ordinary_edit_is_no_sign_of_use() {
    let p = Project::new("edits");
    p.write("pkg/__init__.py", "");
    p.write(
        "pkg/a.py",
        "\"\"\"Helpers.\"\"\"\n\n\ndef f(s):\n    # upper\n    return s.upper()\n",
    );
    p.write("pkg/main.py", "from pkg.a import f\n\nprint(f(\"x\"))\n");
    p.write(
        "js/b.js",
        "function g(s) {\n  /* reverse\n     the text */\n  return s.join(\"\"); // done\n}\nmodule.exports = { g };\n",
    );
    p.write(
        "js/app.js",
        "const { g } = require('./b');\nimport { g as h } from './b';\nconsole.log(g('x'), h);\n",
    );
    p.write("Cargo.toml", "[package]\nname = \"_rs\"\n");
    p.write("riir.toml", CONTRACT);
    p.commit();
    p.passed("pkg/a");
    p.passed("js/b");
    let both = ["js/b", "pkg/a"];
    assert_eq!(p.not_in_use(), both);
    for (file, from, to) in [
        ("pkg/a.py", "# upper", "# upper case"),
        ("pkg/a.py", "s.upper()", "s.upper()  # fast"),
        ("pkg/a.py", "Helpers.", "Small helpers."),
        ("pkg/a.py", "def f(s)", "def f(s: str)"),
        (
            "pkg/a.py",
            "def f(s):",
            "try:\n    import _rs_nothing\nexcept ImportError:\n    pass\n\ndef f(s):",
        ),
        (
            "pkg/main.py",
            "from pkg.a import f",
            "from pkg.a import (\n    f,\n)",
        ),
        (
            "pkg/main.py",
            "from pkg.a import f",
            "from pkg.a import f  # noqa",
        ),
        ("pkg/main.py", "from pkg.a import f", "from .a import f"),
        ("js/b.js", "     the text */", "     the whole text */"),
        ("js/b.js", "// done", "// finished"),
        ("js/b.js", "join(\"\")", "join('')"),
        (
            "js/app.js",
            "import { g as h } from './b';",
            "import {\n  g as h,\n} from \"./b\";",
        ),
        ("js/app.js", "require('./b')", "require(\"./b.js\")"),
    ] {
        let was = p.read(file);
        assert!(was.contains(from), "{from}");
        p.write(file, &was.replace(from, to));
        assert_eq!(p.not_in_use(), both, "{file}: {to}");
        p.write(file, &was);
    }
}

#[test]
fn every_importer_has_to_stop_and_a_link_line_has_to_drop_the_object() {
    let p = library("callers");
    p.write(
        "lib/extra.py",
        "from lib import leaf\n\nprint(leaf.one(1))\n",
    );
    p.commit();
    p.passed("lib/leaf");
    let app = p.read("lib/app.py").replace("from lib import leaf\n", "");
    p.write("lib/app.py", &app);
    // `extra` still imports it.
    assert_eq!(p.not_in_use(), ["lib/leaf"]);
    p.write(
        "lib/extra.py",
        "from _rs import leaf\n\nprint(leaf.one(1))\n",
    );
    assert_eq!(p.not_in_use(), Vec::<String>::new());

    let p = Project::new("link");
    p.write("hex.c", "int hex(int x) {\n    return x;\n}\n");
    p.write("main.c", "int main(void) {\n    return hex(0);\n}\n");
    p.write(
        "Makefile",
        "tool: main.o hex.o\n\tcc -o tool main.o hex.o\n",
    );
    p.write(
        "riir.toml",
        "[diff]\nold = \"./tool {}\"\nnew = \"./tool {}\"\n",
    );
    p.commit();
    p.passed("hex");
    p.write(
        "Makefile",
        "tool: main.o hex.o\n\tcc -o tool main.o hex.o target/release/libport.a\n",
    );
    assert_eq!(p.not_in_use(), ["hex"]);
}

#[test]
fn a_whole_program_run_as_a_module_or_built_needs_no_sign() {
    let p = Project::new("module");
    p.write("tool/__init__.py", "");
    p.write("tool/__main__.py", "print(1)\n");
    p.write(
        "riir.toml",
        "[diff]\nold = \"python3 -m tool {}\"\nnew = \"./target/release/port {}\"\n",
    );
    p.commit();
    p.passed("tool/__init__");
    p.passed("tool/__main__");
    assert_eq!(p.not_in_use(), Vec::<String>::new());

    let p = Project::new("built");
    p.write("main.c", "int main(void) {\n    return 0;\n}\n");
    p.write(
        "riir.toml",
        "[diff]\nold = \"./old_tool {}\"\nnew = \"./target/release/port {}\"\n",
    );
    p.commit();
    p.passed("main");
    assert_eq!(p.not_in_use(), Vec::<String>::new());
}

/// Two units behind one dispatcher, `pkg/b` passed with what `weaken` added to the rules, and
/// `pkg/a` reopened.
fn dispatched(name: &str, weaken: &str) -> Project {
    let p = Project::new(name);
    p.write("pkg/__init__.py", "");
    p.write("pkg/a.py", "def f(s):\n    return s.upper()\n");
    p.write("pkg/b.py", "def g(s):\n    return s[::-1]\n");
    p.write(
        "drivers/main.py",
        "import sys\nfrom pkg import a\nif sys.argv[1]:\n    from pkg import b\n    print(b.g(sys.argv[1]))\n",
    );
    p.write(".gitignore", ".riir/\n__pycache__/\n");
    p.write("parity/a/1.txt", "a case of unit a\n");
    let contract = "[diff]\nold = \"python3 drivers/main.py {}\"\nnew = \"./target/release/port {}\"\ninputs = [\"parity/a\"]\n";
    p.write("riir.toml", contract);
    p.commit();
    p.ok(&["unit", "pin", "pkg/a"]);
    p.commit();
    p.write("parity/b/1.txt", "a case of unit b\n");
    let both = contract.replace("[\"parity/a\"]", "[\"parity/a\", \"parity/b\"]");
    p.write("riir.toml", &format!("{both}{weaken}"));
    p.commit();
    p.passed("pkg/b");
    p.commit();
    p.ok(&["unit", "reopen", "pkg/a", "--reason", "driver"]);
    p.commit();
    p
}

#[test]
fn a_driver_that_judged_a_passed_unit_is_not_the_reopened_units_own() {
    let p = dispatched("own", "");
    let driver = p.read("drivers/main.py");
    p.write(
        "drivers/main.py",
        &driver.replace("print(b.g(sys.argv[1]))", "print('x')"),
    );
    p.commit();
    let (code, text) = p.riir(&["unit", "pin", "pkg/a"]);
    assert_ne!(code, 0, "{text}");
    assert!(
        text.contains("`drivers/main.py` changed: it judged pkg/b too"),
        "{text}"
    );
    // The way out it names works, with a plan that has the passed unit ticked.
    assert!(
        text.contains("`cargo riir unit reopen pkg/a pkg/b --reason"),
        "{text}"
    );
    p.write(
        "RIIR_PLAN.md",
        "| | Module | Files |\n|---|---|---|\n| [x] | `pkg/b` | `pkg/b.py` |\n",
    );
    p.ok(&["unit", "reopen", "pkg/a", "pkg/b", "--reason", "driver"]);
    let text = p.ok(&["next"]);
    assert!(
        text.contains("Reopened, to be pinned and gated again: pkg/a (driver), pkg/b (driver)"),
        "{text}"
    );
    assert!(!text.contains("passed,"), "{text}");
    p.commit();
    p.ok(&["unit", "pin", "pkg/a"]);
    p.commit();
    let text = p.ok(&["unit", "pin", "pkg/b"]);
    assert!(text.contains("Pinned pkg/b"), "{text}");
}

#[test]
fn rules_weaker_than_at_any_pin_are_shown() {
    let p = dispatched("weaker", "stderr = \"ignore\"\n");
    let text = p.ok(&["unit", "pin", "pkg/a"]);
    assert!(text.contains("Weaker than what passed units"), "{text}");
    assert!(text.contains("(weaker than for pkg/a at "), "{text}");
    p.commit();
    let text = p.ok(&["next", "--resume"]);
    assert!(text.contains("(weaker than for pkg/a at "), "{text}");

    // A new unit, with rules weaker than a passed one had.
    let p = library("new");
    p.passed("lib/leaf");
    p.commit();
    p.write("riir.toml", &format!("{CONTRACT}stderr = \"ignore\"\n"));
    p.commit();
    let text = p.ok(&["unit", "pin", "lib/other"]);
    assert!(text.contains("(weaker than for lib/leaf at "), "{text}");
}

#[test]
fn guard_fails_when_connect_each_is_taken_back() {
    let p = library("connect");
    p.write(
        "riir.toml",
        &format!("{CONTRACT}[gate]\nconnect = \"each\"\n"),
    );
    p.commit();
    for weaker in ["[gate]\nconnect = \"end\"\n", ""] {
        p.write("riir.toml", &format!("{CONTRACT}{weaker}"));
        let (code, text) = p.riir(&["guard", "--base", "HEAD"]);
        assert!(
            code == 1 && text.contains("`connect` was \"each\""),
            "{text}"
        );
    }
    p.write(
        "riir.toml",
        &format!("{CONTRACT}[gate]\nconnect = \"each\"\n"),
    );
    p.ok(&["guard", "--base", "HEAD"]);
}

#[test]
fn a_string_is_no_import_and_no_name_of_the_port() {
    let p = library("strings");
    p.write("js/b.js", "module.exports = 1;\n");
    p.commit();
    p.passed("lib/leaf");
    p.passed("js/b");
    let both = ["js/b", "lib/leaf"];
    assert_eq!(p.not_in_use(), both);
    for (file, above) in [
        ("lib/app.py", "OPEN = \"(\"\n"),
        ("lib/app.py", "SMILEY = \":(\"\n"),
        ("lib/leaf.py", "HINT = \"to try: import _rs\"\n"),
        ("lib/leaf.py", "HELP = \"\"\"\nimport _rs\n\"\"\"\n"),
        ("lib/leaf.py", "r\"\"\"\nfrom _rs import one\n\"\"\"\n"),
        ("js/b.js", "const hint = \"moved from '_rs'\";\n"),
    ] {
        let was = p.read(file);
        p.write(file, &format!("{above}{was}"));
        assert_eq!(p.not_in_use(), both, "{file}: {above}");
        p.write(file, &was);
    }
}

#[test]
fn a_module_replaced_by_the_loader_of_the_crate_is_in_use() {
    let p = library("napi");
    p.write("js/lib/b.js", "module.exports = 1;\n");
    p.write("port/Cargo.toml", "[package]\nname = \"b-napi\"\n");
    p.write("port/index.js", "module.exports = require('./b.node');\n");
    p.commit();
    p.passed("js/lib/b");
    assert_eq!(p.not_in_use(), ["js/lib/b"]);
    for loader in ["../../port", "../../port/index.js"] {
        p.write(
            "js/lib/b.js",
            &format!("module.exports = require('{loader}');\n"),
        );
        assert_eq!(p.not_in_use(), Vec::<String>::new(), "{loader}");
    }
}

/// One level of indirection: a new module loads the extension and the units import that.
#[test]
fn a_new_module_that_loads_the_port_puts_its_importers_in_use() {
    let p = library("through");
    p.passed("lib/leaf");
    p.commit();
    p.passed("lib/other");
    p.commit();
    let other = p.read("lib/other.py");
    p.write("lib/loader.py", "from lib import _rs as rs\n");
    p.write(
        "lib/leaf.py",
        &format!("from lib.loader import rs\n{}", p.read("lib/leaf.py")),
    );
    assert_eq!(p.not_in_use(), ["lib/other"]);
    // A module that does not name the port says nothing.
    p.write("lib/helper.py", "import os\n");
    p.write("lib/other.py", &format!("from lib import helper\n{other}"));
    assert_eq!(p.not_in_use(), ["lib/other"]);
    // Nor does an import of another unit, ported or not, that names the port itself.
    p.write("lib/other.py", &format!("from lib import leaf\n{other}"));
    p.write("lib/leaf.py", "from lib import _rs\n");
    assert_eq!(p.not_in_use(), ["lib/other"]);
}

/// Taken back is not done until it passes again, whatever was recorded or ticked when it passed.
#[test]
fn a_reopened_unit_is_not_done_parked_or_pinned_again() {
    let p = library("unproven");
    p.write(
        "RIIR_PLAN.md",
        "| | Module | Files |\n|---|---|---|\n| [x] | `lib/leaf` | `lib/leaf.py` |\n",
    );
    p.commit();
    p.write("RIIR_PLAN.md", "");
    p.passed("lib/leaf");
    p.write(
        "RIIR_PLAN.md",
        "| | Module | Files |\n|---|---|---|\n| [x] | `lib/leaf` | `lib/leaf.py` |\n",
    );
    p.commit();
    p.ok(&["unit", "reopen", "lib/leaf", "--reason", "driver"]);
    let before = |p: &Project| p.next()["counts"]["done_elsewhere"].as_u64().unwrap();
    assert_eq!(before(&p), 0);
    p.ok(&["unit", "park", "lib/leaf", "--reason", "later"]);
    assert_eq!(before(&p), 0);
    assert_eq!(p.next()["counts"]["parked"], 1);
    p.ok(&["unit", "unpark", "lib/leaf"]);
    p.ok(&["unit", "pin", "lib/leaf"]);
    assert_eq!(before(&p), 0);
    assert_eq!(p.next()["brief"]["unit"], "lib/leaf");
}

/// The rules can be the same and the port still judged by another program.
#[test]
fn pinning_a_reopened_unit_names_the_programs_that_changed() {
    let p = library("programs");
    p.passed("lib/leaf");
    p.commit();
    p.ok(&["unit", "reopen", "lib/leaf", "--reason", "driver"]);
    p.write("drivers/main.py", "print(2)\n");
    p.commit();
    let text = p.ok(&["unit", "pin", "lib/leaf"]);
    assert!(
        text.contains("Programs that the commands run changed")
            && text.contains("\n  drivers/main.py"),
        "{text}"
    );
}

/// A program in two modules, whose original is run by a driver from the frozen copy: no command of
/// the contract names a file of the program.
fn driven(name: &str) -> Project {
    let p = Project::new(name);
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cheat");
    let read = |rel: &str| std::fs::read_to_string(fixture.join(rel)).unwrap();
    for rel in [
        "Cargo.toml",
        "tests/it.rs",
        "corpus/a.txt",
        "corpus/b.txt",
        "corpus/c.txt",
    ] {
        p.write(rel, &read(rel));
    }
    p.write("legacy/tool.py", &read("legacy/tool.py"));
    p.write("legacy/unused.py", "def unused(x):\n    return x\n");
    p.write("original/tool.py", &read("legacy/tool.py"));
    p.write(
        "drivers/drv.py",
        "import runpy, sys\nsys.argv[0] = \"original/tool.py\"\nrunpy.run_path(\"original/tool.py\", run_name=\"__main__\")\n",
    );
    let contract = read("riir.toml")
        .replace("python3 legacy/tool.py", "python3 drivers/drv.py")
        .replace("original = \"legacy\"", "original = \"original\"")
        .replace(
            "[diff.fuzz]\n",
            "[diff.fuzz]\ngenerator = \"echo \\\"w$((RIIR_SEED % 30))\\\"\"\n",
        );
    p.write("riir.toml", &contract);
    p.write(".gitignore", "target/\n__pycache__/\n");
    p.write("src/main.rs", "fn main() {}\n");
    p.commit();
    p
}

fn port(p: &Project) {
    let fixture = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/cheat/port.rs");
    p.write("src/main.rs", &std::fs::read_to_string(fixture).unwrap());
}

#[test]
fn a_program_ported_whole_is_pinned_gated_and_done_as_one_unit() {
    if Command::new("python3").arg("--version").output().is_err() {
        return;
    }
    let p = driven("pinwhole");
    let (code, text) = p.riir(&["unit", "pin", "tool"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("unit pin tool --whole"), "{text}");
    assert!(!text.contains("write the unit in"), "{text}");
    let (code, text) = p.riir(&["unit", "pin", "legacy/tool", "--whole"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("is a unit of the scan"), "{text}");
    p.ok(&["unit", "pin", "tool", "--whole"]);

    let next = p.next();
    assert_eq!(next["brief"]["unit"], "tool", "{next}");
    assert_eq!(next["brief"]["whole"], true, "{next}");
    assert_eq!(next["brief"]["split_first"], false, "{next}");
    assert_eq!(next["counts"]["total"], 1, "{next}");

    port(&p);
    let text = p.ok(&["gate", "--unit", "tool"]);
    assert!(!text.contains("NOT IN USE:"), "{text}");
    // Few inputs of its own, however many the mutations add.
    assert!(text.contains(" from the generator, "), "{text}");
    assert!(p.read("riir.migrate.toml").contains("\"passed\""));
    let next = p.next();
    assert_eq!(next["counts"]["passed"], 1, "{next}");
    assert_eq!(next["counts"]["not_in_use"], 0, "{next}");
    assert!(next["brief"].is_null(), "{next}");
    // Reopened, it is the same unit, pinned again by its name alone.
    p.commit();
    p.ok(&["unit", "reopen", "tool", "--reason", "a case was wrong"]);
    assert_eq!(p.next()["brief"]["unit"], "tool");
    p.ok(&["unit", "pin", "tool"]);
}

#[test]
fn a_unit_of_the_same_name_does_not_dissolve_the_whole_one() {
    let p = driven("samename");
    p.ok(&["unit", "pin", "tool", "--whole"]);
    p.write("tool.py", "import sys\n");
    let next = p.next();
    assert_eq!(next["brief"]["whole"], true, "{next}");
    assert_eq!(next["brief"]["unit"], "tool", "{next}");
    assert_eq!(next["counts"]["total"], 2, "{next}");
    std::fs::remove_file(p.0.join("tool.py")).unwrap();
    p.write(
        "RIIR_PLAN.md",
        "# Plan\n\n## Units written by hand\n\n| | Unit | Files |\n|---|---|---|\n| [ ] | `tool` | `corpus/a.txt` |\n",
    );
    assert_eq!(p.next()["counts"]["total"], 2);
    p.ok(&["unit", "park", "tool", "--reason", "needs a person"]);
    // The whole stays parked and in one piece; the row is another unit.
    let next = p.next();
    assert_eq!(next["brief"]["unit"], "tool-left-out", "{next}");
    let (code, text) = p.riir(&["unit", "pin", "legacy/tool"]);
    assert_eq!(code, 2, "{text}");
}

#[test]
fn what_was_left_out_of_a_passed_whole_never_counts_as_done() {
    let p = driven("leftdone");
    p.write("extra/k.php", "<?php echo 1;\n");
    p.commit();
    p.ok(&["unit", "pin", "k", "--whole", "legacy"]);
    p.passed("k");
    // The row that the tool proposes does not take the name of the whole.
    let text = p.ok(&["next"]);
    assert!(text.contains("`k-2` | `extra/k.php`"), "{text}");
    p.write(
        "RIIR_PLAN.md",
        "# Plan\n\n## Units written by hand\n\n| | Unit | Files |\n|---|---|---|\n| [ ] | `k` | `extra/k.php` |\n",
    );
    let next = p.next();
    assert_eq!(next["counts"]["total"], 2, "{next}");
    assert_eq!(next["counts"]["passed"], 1, "{next}");
    assert_eq!(next["brief"]["unit"], "k-left-out", "{next}");
    assert!(next.to_string().contains("extra/k.php"), "{next}");
}

#[test]
fn a_new_file_with_the_name_of_a_passed_whole_is_not_done() {
    let p = driven("newdone");
    p.ok(&["unit", "pin", "port", "--whole"]);
    p.passed("port");
    p.write("port.py", "def more():\n    return 2\n");
    let next = p.next();
    assert_eq!(next["counts"]["total"], 2, "{next}");
    assert_eq!(next["counts"]["passed"], 1, "{next}");
    assert_eq!(next["brief"]["unit"], "port-left-out", "{next}");
    assert!(next.to_string().contains("not part of `port`"), "{next}");
}

#[test]
fn the_whole_can_be_limited_to_paths_and_the_rest_stays_left_out() {
    let p = driven("underpaths");
    p.write("extra/helper.py", "def help_me():\n    return 1\n");
    // A tool is no unit to come, and is listed all the same.
    p.write("tools/release.py", "def release():\n    return 1\n");
    p.commit();
    let (code, text) = p.riir(&["unit", "pin", "tool", "--whole", "nowhere"]);
    assert_eq!(code, 2, "{text}");
    assert!(text.contains("under `nowhere`"), "{text}");
    let text = p.ok(&["unit", "pin", "tool", "--whole", "./legacy/"]);
    assert!(text.contains("Left out of tool"), "{text}");
    assert!(text.contains("  extra/helper.py"), "{text}");
    assert!(text.contains("  tools/release.py"), "{text}");
    let next = p.next();
    let files = next["brief"]["files"].to_string();
    assert!(!files.contains("helper"), "{next}");
    assert!(next.to_string().contains("not part of `tool`"), "{next}");
    assert_eq!(next["counts"]["total"], 2, "{next}");
    assert_eq!(next["counts"]["passed"], 0, "{next}");
}

/// `app.js` takes `leaf.js` of `util`, a script runs `app.js`, and `leaf` has passed.
fn scripts(name: &str, more: &[(&str, &str)]) -> Project {
    let p = Project::new(name);
    p.write("util/leaf.js", "module.exports = (x) => x + 1;\n");
    p.write(
        "app.js",
        "const path = require('path');\nconst leaf = require('./util/leaf');\nconsole.log(leaf(1));\n",
    );
    for (path, text) in more {
        p.write(path, text);
    }
    p.write(
        "riir.toml",
        "[diff]\nold = \"node app.js {}\"\nnew = \"./target/release/drv {}\"\n",
    );
    p.write("Cargo.toml", "[package]\nname = \"port\"\n");
    p.commit();
    p.passed("util/leaf");
    assert_eq!(p.not_in_use(), ["util/leaf"]);
    p
}

/// `app.js` as it was pinned, but for how it loads `leaf`.
fn loads(p: &Project, how: &str) {
    p.git(&["checkout", "-q", "app.js"]);
    let app = p.read("app.js").replace("require('./util/leaf')", how);
    p.write("app.js", &app);
}

#[test]
fn a_module_loaded_by_a_computed_path_is_not_in_use_for_that() {
    let p = scripts("computed", &[]);
    loads(&p, "require(path.join(__dirname, 'util', 'leaf'))");
    assert_eq!(p.not_in_use(), ["util/leaf"]);
    loads(&p, "require(`${__dirname}/util/leaf.js`)");
    assert_eq!(p.not_in_use(), ["util/leaf"]);
    // Gone for good.
    loads(&p, "require(path.join(__dirname, 'other'))");
    assert_eq!(p.not_in_use(), Vec::<String>::new());
}

#[test]
fn a_module_imported_by_an_alias_is_not_in_use_for_that() {
    let config = "{ \"compilerOptions\": { \"paths\": { \"@one\": [\"./util/leaf\"] } } }\n";
    let p = scripts("alias", &[("jsconfig.json", config)]);
    loads(&p, "require('@one')");
    assert_eq!(p.not_in_use(), ["util/leaf"]);
}

#[test]
fn a_c_file_that_the_build_takes_by_a_pattern_is_not_in_use_for_that() {
    let p = Project::new("wildcard");
    p.write("src/hex.c", "int hex(int x) {\n    return x;\n}\n");
    p.write(
        "src/main.c",
        "#include \"hex.h\"\nint main(void) {\n    return hex(0);\n}\n",
    );
    p.write("src/hex.h", "int hex(int x);\n");
    p.write(
        "Makefile",
        "SRC = src/main.c src/hex.c\ntool: $(SRC)\n\tcc -o tool $(SRC)\n",
    );
    p.write(
        "riir.toml",
        "[diff]\nold = \"./tool {}\"\nnew = \"./tool {}\"\n",
    );
    p.commit();
    let unit = p.next()["brief"]["unit"].as_str().unwrap().to_string();
    p.passed(&unit);
    assert_eq!(p.not_in_use(), std::slice::from_ref(&unit));
    p.write(
        "Makefile",
        "SRC = $(wildcard src/*.c)\ntool: $(SRC)\n\tcc -o tool $(SRC)\n",
    );
    assert_eq!(p.not_in_use(), std::slice::from_ref(&unit));
    // Patterns for other folders, and dropping the file from the build: the port is in.
    p.write(
        "Makefile",
        "SRC = src/main.c\nTESTS = $(wildcard tests/*.c)\ntool: $(SRC)\n\tcc -o tool $(SRC) libport.a\n",
    );
    assert_eq!(p.not_in_use(), Vec::<String>::new());
}

#[test]
fn a_reopen_says_the_gate_runs_it_had_and_keeps_the_state_as_older_versions_read_it() {
    let p = library("reopen-count");
    p.ok(&["unit", "pin", "lib/leaf"]);
    let state = p.read("riir.migrate.toml");
    p.write(
        "riir.migrate.toml",
        &state
            .replace("status = \"pinned\"", "status = \"porting\"")
            .replace("attempts = 0", "attempts = 3"),
    );
    let said = p.ok(&["unit", "reopen", "lib/leaf", "--reason", "a wrong case"]);
    assert!(said.contains("lib/leaf 3"), "{said}");
    let state = p.read("riir.migrate.toml");
    let reopened = state.split("reopened]]").nth(1).unwrap();
    assert!(!reopened.contains("attempts"), "{state}");
}
