//! End to end: `coverage` lists what no case runs of the original.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const PYTHON: &str = r#""""What it is."""
import sys
from helper import twice

TABLE = {
    "a": 1,
    "b": 2,
}


class Shape:
    @property
    def area(self):
        return 0

    def name(self):
        return "shape"


def main():
    text = sys.stdin.read()
    if text.startswith("a"):
        print("a!")
    elif text.startswith("z"):
        for x in range(3):
            print(x)
    else:
        print(twice(text))
    print(Shape().name())


main()
"#;
const JAVASCRIPT: &str = r#"// What it is.
const { twice } = require("./helper");

class Shape {
  area() {
    return 0;
  }
  name() {
    return "shape";
  }
}

const text = require("fs").readFileSync(0, "utf8");
if (text.startsWith("a")) {
  console.log("a!");
} else if (text.startsWith("z")) {
  for (let x = 0; x < 3; x++) {
    console.log(x);
  }
} else {
  console.log(twice(text));
}
console.log(new Shape().name());
"#;

fn riir(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["riir", "coverage"])
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn out(o: &Output) -> String {
    String::from_utf8_lossy(&o.stdout).into_owned()
}

fn json(dir: &Path, args: &[&str]) -> Value {
    let mut all = vec!["--json"];
    all.extend(args);
    let o = riir(dir, &all);
    let error = String::from_utf8_lossy(&o.stderr).into_owned();
    serde_json::from_slice(&o.stdout).unwrap_or_else(|_| panic!("{error}"))
}

fn project(name: &str, contract: &str, files: &[(&str, &str)]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-cover-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let all = files.iter().copied();
    for (file, text) in all.chain([
        ("riir.toml", contract),
        ("in/a", "abc"),
        ("in/q", "q"),
        ("in/z", "z"),
    ]) {
        let to = dir.join(file);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, text).unwrap();
    }
    dir
}

fn contract(old: &str, sources: &str, inputs: &[&str]) -> String {
    let mut text = format!("[diff]\nold = \"{old}\"\nnew = \"true\"\n{sources}\n");
    for i in inputs {
        text.push_str(&format!(
            "[[diff.case]]\nname = \"{i}\"\nstdin = \"in/{i}\"\n"
        ));
    }
    text
}

fn python(name: &str, sources: &str, inputs: &[&str]) -> PathBuf {
    let files = [
        ("old/main.py", PYTHON),
        ("old/helper.py", "def twice(x):\n    return x + x\n"),
        ("old/lonely.py", "def f():\n    return 1\n"),
        ("old/tests/test_x.py", "x = 1\n"),
    ];
    project(
        name,
        &contract("python3 old/main.py", sources, inputs),
        &files,
    )
}

fn javascript(name: &str, inputs: &[&str]) -> PathBuf {
    let files = [
        ("old/main.js", JAVASCRIPT),
        ("old/helper.js", "exports.twice = (x) => x + x;\n"),
        ("old/lonely.js", "exports.x = 1;\n"),
        ("old/node_modules/x/index.js", "exports.x = 1;\n"),
    ];
    let contract = contract("node old/main.js", "old_sources = [\"old\"]", inputs);
    project(name, &contract, &files)
}

fn has(program: &str) -> bool {
    Command::new(program).arg("--version").output().is_ok()
}

fn names(r: &Value) -> Vec<String> {
    let all = r["not_called"].as_array().unwrap().iter();
    all.map(|f| {
        format!(
            "{}:{} {}",
            f["path"].as_str().unwrap(),
            f["line"],
            f["name"].as_str().unwrap()
        )
    })
    .collect()
}

fn stretches(r: &Value) -> Vec<String> {
    let all = r["not_run"].as_array().unwrap().iter();
    all.map(|s| {
        format!(
            "{}:{}-{}",
            s["path"].as_str().unwrap(),
            s["first"],
            s["last"]
        )
    })
    .collect()
}

fn not_loaded(r: &Value) -> Vec<&str> {
    let all = r["files"].as_array().unwrap().iter();
    all.filter(|f| f["loaded"] == false)
        .map(|f| f["path"].as_str().unwrap())
        .collect()
}

#[test]
fn python_code_that_no_case_runs_is_listed_until_a_case_runs_it() {
    let sources = "old_sources = [\"old\"]";
    let dir = python("py", sources, &["a", "q"]);
    let r = json(&dir, &[]);
    assert_eq!(names(&r), ["old/main.py:12 Shape.area"], "{r:#}");
    assert_eq!(stretches(&r), ["old/main.py:25-26"], "{r:#}");
    assert_eq!(not_loaded(&r), ["old/lonely.py"], "{r:#}");
    assert_eq!(r["notes"].as_array().unwrap().len(), 0, "{r:#}");

    std::fs::write(
        dir.join("riir.toml"),
        contract("python3 old/main.py", sources, &["a", "q", "z"]),
    )
    .unwrap();
    let after = json(&dir, &[]);
    assert!(stretches(&after).is_empty(), "{after:#}");
    assert_eq!(after["lines"], r["lines"]);
}

#[test]
fn javascript_code_that_no_case_runs_is_listed_until_a_case_runs_it() {
    if !has("node") {
        return;
    }
    let r = json(&javascript("js", &["a", "q"]), &[]);
    assert_eq!(names(&r), ["old/main.js:5 area"], "{r:#}");
    assert_eq!(stretches(&r), ["old/main.js:17-18"], "{r:#}");
    assert_eq!(not_loaded(&r), ["old/lonely.js"], "{r:#}");
    let after = json(&javascript("js2", &["a", "q", "z"]), &[]);
    assert!(stretches(&after).is_empty(), "{after:#}");
}

#[test]
fn a_table_counts_as_one_statement() {
    let r = json(
        &python("table", "old_sources = [\"old/helper.py\"]", &["q"]),
        &[],
    );
    assert_eq!(
        (&r["lines"], &r["lines_run"]),
        (&2.into(), &2.into()),
        "{r:#}"
    );
    let r = json(
        &python("table2", "old_sources = [\"old/main.py\"]", &["q"]),
        &[],
    );
    // Two imports, the table, a class with two methods, `main` with 9 lines, and its call.
    assert_eq!(r["files"].as_array().unwrap().len(), 1, "{r:#}");
    assert!(r["lines"].as_u64().unwrap() < 22, "{r:#}");
}

#[test]
fn the_environment_of_the_contract_is_kept() {
    let extra = "old_sources = [\"old\"]\nclean_env = true\n[diff.env]\nPYTHONPATH = \"lib\"\nPATH = \"/usr/bin:/bin:/usr/local/bin:/opt/homebrew/bin\"\n";
    let dir = python("env", extra, &["q"]);
    std::fs::create_dir(dir.join("lib")).unwrap();
    std::fs::rename(dir.join("old/helper.py"), dir.join("lib/helper.py")).unwrap();
    let r = json(&dir, &[]);
    assert!(r["lines_run"].as_u64().unwrap() > 5, "{r:#}");
    assert_eq!(r["notes"].as_array().unwrap().len(), 0, "{r:#}");
}

#[test]
fn without_an_original_it_says_what_it_cannot_know() {
    let r = json(&python("none", "", &["q"]), &[]);
    assert!(not_loaded(&r).is_empty(), "{r:#}");
    assert!(
        r["notes"][0].as_str().unwrap().contains("--original PATH"),
        "{r:#}"
    );
}

#[test]
fn nothing_measured_is_not_a_pass() {
    let dir = python("nothing", "old_sources = [\"old\"]", &["q"]);
    std::fs::write(
        dir.join("riir.toml"),
        contract("cat", "old_sources = [\"old\"]", &["q"]),
    )
    .unwrap();
    let o = riir(&dir, &["--fail-under", "0"]);
    assert_eq!(o.status.code(), Some(2));
    assert!(String::from_utf8_lossy(&o.stderr).contains("--lcov"));
}

#[test]
fn the_program_is_not_disturbed() {
    // It closes what it did not open, has a module named as one of Python's, and warns twice.
    let main = "import os, warnings\nos.closerange(3, 256)\nlog = open('out.log', 'w')\nlog.write('hello\\n')\nx = 1\nlog.write('world\\n')\nlog.close()\nimport ast, late\nassert ast.mine\n";
    let dir = project(
        "calm",
        &contract("python3 old/main.py", "", &["q"]),
        &[
            ("old/main.py", main),
            ("old/ast.py", "mine = True\nprint('once')\n"),
            ("old/late.py", "def f(): return 1\n"),
        ],
    );
    let r = json(&dir, &[]);
    assert!(stretches(&r).is_empty(), "{r:#}");
    assert_eq!(names(&r), ["old/late.py:1 f"], "{r:#}");
    let left = std::fs::read_to_string(dir.join("out.log")).unwrap();
    assert_eq!(left, "hello\nworld\n");
    // The line of a function that is all in it does not count as run.
    let (lines, ran) = (r["lines"].as_u64(), r["lines_run"].as_u64());
    assert_eq!(lines, ran.map(|n| n + 1), "{r:#}");
}

#[test]
fn a_translation_is_not_measured_as_the_file() {
    if !has("node") {
        return;
    }
    let hook = "const fs = require('fs');\nrequire.extensions['.ts'] = (m, f) => m._compile(fs.readFileSync(f, 'utf8').replace(/^\\/\\/.*\\n/gm, ''), f);\nrequire('./a.ts');\n";
    let files = [
        ("old/main.js", hook),
        (
            "old/a.ts",
            "// one\n// two\nconst used = () => 1;\nused();\n",
        ),
    ];
    let dir = project(
        "ts",
        &contract("node old/main.js", "old_sources = [\"old\"]", &["q"]),
        &files,
    );
    let r = json(&dir, &[]);
    let note = r["notes"].to_string();
    assert!(
        note.contains("old/a.ts (Node.js ran a translation"),
        "{r:#}"
    );
    assert!(stretches(&r).is_empty() && names(&r).is_empty(), "{r:#}");
    let gate = riir(&dir, &["--fail-under", "50"]);
    assert_eq!(gate.status.code(), Some(1));
    assert!(!out(&gate).contains("every line"), "{}", out(&gate));
    let only = riir(&dir, &["--original", "old/a.ts"]);
    assert_eq!(only.status.code(), Some(2));
}

#[test]
fn types_that_node_takes_away_are_measured() {
    let strips = Command::new("node")
        .args(["--experimental-strip-types", "-e", "1"])
        .output();
    if !strips.is_ok_and(|o| o.status.success()) {
        return;
    }
    let files = [
        (
            "old/t.ts",
            "import { u } from './u.ts';\nconst x: number = 1;\nif (x > 1) {\n  console.log('no');\n}\nu(x);\n",
        ),
        (
            "old/u.ts",
            "export function u(x: number): number {\n  if (x > 5) {\n    return 0;\n  }\n  return x;\n}\n",
        ),
    ];
    let old = "node --experimental-strip-types old/t.ts";
    let contract = contract(old, "old_sources = [\"old\"]", &["q"]);
    let r = json(&project("strip", &contract, &files), &[]);
    assert_eq!(stretches(&r), ["old/t.ts:4-4", "old/u.ts:3-3"], "{r:#}");
}

#[test]
fn a_small_function_in_a_line_that_ran_does_not_take_it_away() {
    if !has("node") {
        return;
    }
    let main = "const p = Promise.resolve(1);\np.catch(() => {});\np.then((x) => x, (e) => e);\n";
    let contract = contract("node old/main.js", "old_sources = [\"old\"]", &["q"]);
    let r = json(&project("small", &contract, &[("old/main.js", main)]), &[]);
    assert_eq!(
        (&r["lines"], &r["lines_run"]),
        (&3.into(), &3.into()),
        "{r:#}"
    );
}

#[test]
fn a_module_with_a_query_is_the_file() {
    if !has("node") {
        return;
    }
    let files = [
        ("old/main.mjs", "await import('./q.mjs?x=1');\n"),
        (
            "old/q.mjs",
            "\u{feff}export const x = 'ñ🦀';\nif (x === 1) {\n  console.log(x);\n}\n",
        ),
    ];
    let contract = contract("node old/main.mjs", "old_sources = [\"old\"]", &["q"]);
    let r = json(&project("query", &contract, &files), &[]);
    assert!(not_loaded(&r).is_empty(), "{r:#}");
    assert_eq!(stretches(&r), ["old/q.mjs:3-3"], "{r:#}");
}

#[test]
fn fail_under_is_a_gate() {
    let dir = python("under", "old_sources = [\"old\"]", &["q"]);
    assert_eq!(riir(&dir, &["--fail-under", "10"]).status.code(), Some(0));
    assert_eq!(riir(&dir, &["--fail-under", "99"]).status.code(), Some(1));
}

#[test]
fn a_report_of_another_tool_is_read() {
    let dir = project(
        "lcov",
        &contract("./prog", "old_sources = [\"src\"]", &["q"]),
        &[
            (
                "src/a.c",
                "int f() {\n  return 1;\n}\nint main() {\n  return 0;\n}\n",
            ),
            (
                "l.info",
                "SF:src/a.c\nFN:1,f\nFN:4,main\nFNDA:0,f\nFNDA:1,main\nDA:0,0\nDA:1,0\nDA:2,0\nDA:4,1\nDA:5,1\nend_of_record\n",
            ),
        ],
    );
    let r = json(&dir, &["--lcov", "l.info"]);
    assert_eq!(
        (&r["lines"], &r["lines_run"]),
        (&4.into(), &2.into()),
        "{r:#}"
    );
    assert_eq!(names(&r), ["src/a.c:1 f"], "{r:#}");
}
