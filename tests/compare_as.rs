//! End-to-end: `[[diff.compare]]`, outputs that are the same although their bytes are not.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

struct Project(PathBuf);

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Project {
    /// Each case prints its `.old` file as the original and its `.new` file as the port.
    fn new(name: &str, cases: &[(&str, &str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("riir-as-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (case, old, new) in cases {
            let file = |suffix: &str| dir.join("data").join(format!("{case}.{suffix}"));
            let input = dir.join("in").join(case);
            std::fs::create_dir_all(input.parent().unwrap()).unwrap();
            std::fs::create_dir_all(file("old").parent().unwrap()).unwrap();
            std::fs::write(input, format!("{case}\n")).unwrap();
            std::fs::write(file("old"), old).unwrap();
            std::fs::write(file("new"), new).unwrap();
        }
        Project(dir)
    }

    fn contract(&self, old: &str, new: &str, rest: &str) {
        let toml =
            format!("[diff]\nold = '''{old}'''\nnew = '''{new}'''\ninputs = [\"in\"]\n{rest}\n");
        std::fs::write(self.0.join("riir.toml"), toml).unwrap();
    }

    /// Both programs print to stdout.
    fn printing(name: &str, cases: &[(&str, &str, &str)], rest: &str) -> Self {
        let project = Project::new(name, cases);
        project.contract("cat data/$(cat {}).old", "cat data/$(cat {}).new", rest);
        project
    }

    fn report(&self) -> (Option<i32>, Value) {
        let out = riir(&self.0, &["--json"]);
        let json = serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
        (out.status.code(), json)
    }

    /// The report in every other format.
    fn shown(&self) -> [String; 3] {
        let terminal = riir(&self.0, &["--junit", "junit.xml"]);
        let markdown = riir(&self.0, &["--markdown"]);
        let text = |out: Output| String::from_utf8_lossy(&out.stdout).into_owned();
        let junit = std::fs::read_to_string(self.0.join("junit.xml")).unwrap();
        [text(terminal), text(markdown), junit]
    }
}

fn riir(dir: &Path, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .arg("diff")
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .output()
        .unwrap()
}

fn needed(report: &Value) -> Vec<(String, u64)> {
    let rules = report["comparison"]["rules"].as_array().unwrap();
    rules
        .iter()
        .map(|r| {
            let rule = r["rule"].as_str().unwrap().to_string();
            (rule, r["needed_by"].as_u64().unwrap())
        })
        .collect()
}

const OLD: &str = "{\"at\": 1, \"tags\": [\"a\", \"b\"], \"name\": \"caf\\u00e9\"}\n";
const NEW: &str = "{\"name\":\"café\",\"tags\":[\"b\",\"a\"],\"at\":2}\n";
const WRONG: &str = "{\"name\":\"cafe\",\"tags\":[\"b\",\"a\"],\"at\":2}\n";
const JSON: &str = r#"
[[diff.compare]]
as = "json"
ignore = ["$.at"]
unordered = ["$.tags"]
"#;

#[test]
fn json_is_compared_by_its_values() {
    let project = Project::printing("json", &[("a", OLD, NEW), ("b", OLD, OLD)], JSON);
    let (code, r) = project.report();
    assert_eq!((code, &r["matched"]), (Some(0), &Value::from(2)), "{r}");
    let expected = [
        ("json ignore `$.at`", 1),
        ("json unordered `$.tags`", 1),
        ("json key order", 1),
        ("json spacing", 1),
        ("json string escapes", 1),
    ];
    assert_eq!(needed(&r), expected.map(|(rule, n)| (rule.to_string(), n)));
    assert_eq!(r["comparison"]["inexact"], 1);
    // One digit per output is under `$.at`; the rest gets noticed.
    let planted = &r["comparison"]["planted"];
    assert_eq!(
        (&planted["tried"], &planted["noticed"]),
        (&32.into(), &30.into()),
        "{r}"
    );

    // Without the entry nothing changes: the bytes decide.
    let project = Project::printing("json-off", &[("a", OLD, NEW), ("b", OLD, OLD)], "");
    let (code, r) = project.report();
    assert_eq!((code, &r["matched"]), (Some(1), &Value::from(1)));
    assert!(r.get("compare_notes").is_none(), "{r}");
    assert!(needed(&r).is_empty());
}

#[test]
fn a_wrong_port_still_fails() {
    let project = Project::printing("wrong", &[("a", OLD, WRONG)], JSON);
    let (code, r) = project.report();
    assert_eq!(code, Some(1));
    let diff = &r["cases"][0]["first_diff"];
    assert_eq!(diff["path"], "$.name", "{r}");
    for shown in project.shown() {
        let shown = shown.replace("&quot;", "\"");
        assert!(
            shown.contains("stdout differs at $.name (line 1)"),
            "{shown}"
        );
        assert!(shown.contains("old: \"caf\\u00e9\""), "{shown}");
        assert!(shown.contains("new: \"cafe\""), "{shown}");
    }
}

#[test]
fn stderr_and_files_too() {
    let cases = [("a", OLD, NEW), ("b", OLD, WRONG)];
    let project = Project::new("outputs", &cases);
    let print = |side: &str| {
        format!("cat data/$(cat {{}}).{side} >&2; cat data/$(cat {{}}).{side} > {{out}}/out.json")
    };
    let contract = |rest: &str| {
        project.contract(
            &print("old"),
            &print("new"),
            &format!("stderr = 'strict'\n{rest}"),
        );
        project.report().1
    };
    let r = contract(JSON);
    let problems = |r: &Value, i: usize| r["cases"][i]["problems"].to_string();
    assert_eq!(r["matched"], 1, "{r}");
    assert_eq!(
        problems(&r, 1),
        r#"["stderr differs at $.name (line 1)","`{out}/out.json` differs at $.name (line 1)"]"#
    );
    // Only one of the outputs.
    let r = contract(&JSON.replace("as =", "output = '{out}/*.json'\nas ="));
    assert_eq!(problems(&r, 0), r#"["stderr differs at line 1"]"#);
    let r = contract(&JSON.replace("as =", "output = 'stderr'\nas ="));
    assert_eq!(problems(&r, 0), r#"["`{out}/out.json` differs at line 1"]"#);
    let r = contract(&JSON.replace("as =", "output = 'stdout'\nas ="));
    assert_eq!(r["matched"], 0);
    let unused = &r["compare_notes"]["unused"];
    assert_eq!(
        unused.to_string(),
        r#"["as = json in stdout covers no output"]"#
    );
}

#[test]
fn entries_can_cover_some_cases() {
    let cases = [
        ("api/a", OLD, NEW),
        ("api/b", OLD, NEW),
        ("list", "b\na\nb\n", "a\nb\nb\n"),
    ];
    let project = Project::printing(
        "cases",
        &cases,
        &format!(
            "{}\n[[diff.compare]]\ncase = 'in/list'\nas = 'sorted-lines'\n",
            JSON.replace("as =", "case = 'in/api'\nas =")
        ),
    );
    let (code, r) = project.report();
    assert_eq!(code, Some(0), "{r}");
    assert!(needed(&r).contains(&("sorted-lines in in/list".to_string(), 1)));
    assert!(needed(&r).contains(&("json ignore `$.at` in in/api".to_string(), 2)));
    // The last entry decides, so a stricter one can follow.
    let toml = std::fs::read_to_string(project.0.join("riir.toml")).unwrap();
    let stricter = "\n[[diff.compare]]\ncase = 'in/api/b'\nas = 'text'\n";
    std::fs::write(project.0.join("riir.toml"), toml + stricter).unwrap();
    let (_, r) = project.report();
    assert_eq!(
        (&r["matched"], &r["cases"][1]["ok"]),
        (&2.into(), &false.into())
    );
}

#[test]
fn what_it_cannot_do_is_in_the_report() {
    let cases = [
        ("a", "{\"a\":1,\"a\":2}\n", "{\"a\":1,\"a\":2}\n"),
        ("b", "usage: tool\n", "usage: tool\n"),
    ];
    let rest = "[[diff.compare]]\nas = 'json'\nignore = ['$.b']\nunordered = ['$.a']\n\
                [[diff.compare]]\ncase = 'in/zzz'\nas = 'json'\n";
    let project = Project::printing("notes", &cases, rest);
    for shown in project.shown() {
        for note in [
            "[[diff.compare]] ignore `$.b` matched nothing: a typo, or an entry to remove",
            "[[diff.compare]] unordered `$.a` matched no list: a typo",
            "[[diff.compare]] as = json in in/zzz covers no output: a typo",
            "2 output(s) read as JSON have something else in them, which was compared as text: \
             in/b (stdout of old, line 1, column 1: expected a value)",
            "2 output(s) repeat a key, and each parser keeps the one it likes: \
             `$.a` in in/a (stdout of old)",
        ] {
            assert!(shown.contains(note), "{note}\n{shown}");
        }
    }
    // The cases that did not run may be the ones an entry is for.
    let part = riir(&project.0, &["--case", "in/a", "--json"]);
    let part: Value = serde_json::from_slice(&part.stdout).unwrap();
    assert_eq!(part["compare_notes"]["unused"], Value::Array(Vec::new()));
}

#[test]
fn paths_that_hide_everything_are_not_parity() {
    let rest = "[[diff.compare]]\nas = 'json'\nignore = ['$[*]']\n";
    let project = Project::printing("blind", &[("a", "[\"x\",2]", "[\"y\",3]")], rest);
    for shown in project.shown() {
        assert!(
            shown.contains("The contract hides a whole output in every case"),
            "{shown}"
        );
        assert!(!shown.contains("Parity holds"), "{shown}");
    }
}

#[test]
fn an_accepted_difference_is_pinned_to_the_values() {
    let project = Project::printing("pinned", &[("a", OLD, WRONG)], JSON);
    let pinned = project.report().1["cases"][0]["difference"].to_string();
    let accept = format!(
        "{JSON}\n[[diff.accept]]\ncase = 'in/a'\nreason = 'ASCII only'\ndifference = {pinned}\n"
    );
    let contract = |rest: &str| {
        project.contract("cat data/$(cat {}).old", "cat data/$(cat {}).new", rest);
    };
    contract(&accept);
    // Another order, another layout and another value under `$.at`: the same difference.
    let again = "{\"at\":77,\n\"tags\":[\"a\",\"b\"],\"name\":\"cafe\"}";
    std::fs::write(project.0.join("data/a.new"), again).unwrap();
    assert_eq!(project.report().0, Some(0));
    std::fs::write(project.0.join("data/a.new"), again.replace("cafe", "Cafe")).unwrap();
    assert_eq!(project.report().0, Some(1));
}

#[test]
fn generated_inputs_follow_the_entry_of_their_seed() {
    let project = Project::new("fuzz", &[("api/a", "", "")]);
    std::fs::write(project.0.join("in/api/a"), "some words to change\n").unwrap();
    // The keys change places, whatever the input is.
    project.contract(
        "cat {} > /dev/null; echo '{\"a\":1,\"b\":2}'",
        "cat {} > /dev/null; echo '{\"b\":2,\"a\":1}'",
        "[[diff.compare]]\ncase = 'in/api/*'\nas = 'json'\n",
    );
    let out = riir(&project.0, &["--fuzz", "20", "--seed", "1", "--json"]);
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(
        (&r["failed"], out.status.code()),
        (&0.into(), Some(0)),
        "{r}"
    );
    assert!(r["fuzz"]["matched"].as_u64().unwrap() > 0);
}

#[test]
fn an_order_that_changes_between_runs_is_stable() {
    let project = Project::new("unstable", &[("a", "", "")]);
    let print = r#"f=$(cat n 2>/dev/null || echo 0); echo $((1 - f)) > n
        if [ "$f" = 0 ]; then echo '{"a":[1,2],"b":2}'; else echo '{"b":2,"a":[2,1]}'; fi"#;
    let program = |lines: &str| format!("cat {{}} > /dev/null; {lines}");
    project.contract(
        &program(print),
        &program(print),
        "[[diff.compare]]\nas = 'json'\nunordered = ['$.a']\n",
    );
    assert_eq!(project.report().0, Some(0));
    project.contract(
        &program(print),
        &program(print),
        "[[diff.compare]]\nas = 'json'\n",
    );
    let (code, r) = project.report();
    assert_eq!(code, Some(1));
    let problems = r["cases"][0]["problems"].to_string();
    assert!(
        problems.contains("changes between runs: stdout $.a[0] (line 1) is `1`"),
        "{problems}"
    );
}

#[test]
fn a_failing_input_shrinks_under_the_entry_of_its_seed() {
    let project = Project::new("shrink", &[("api/a", "", "")]);
    std::fs::write(project.0.join("in/api/a"), "some words\nto change\n").unwrap();
    // The order of the keys is never the failure: the size is, once the input has another one.
    let port = "n=$(cat {} | wc -c); [ $n = 21 ] || n=0; echo \"{\\\"b\\\":2,\\\"n\\\":$n}\"";
    project.contract(
        "n=$(cat {} | wc -c); echo \"{\\\"n\\\":$((n)),\\\"b\\\":2}\"",
        port,
        "[[diff.compare]]\ncase = 'in/api'\nas = 'json'\n",
    );
    let out = riir(&project.0, &["--fuzz", "20", "--seed", "1", "--json"]);
    let r: Value = serde_json::from_slice(&out.stdout).unwrap();
    assert_eq!(r["cases"][0]["ok"], true, "{r}");
    let shrunk: Vec<&Value> = r["cases"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| &c["fuzz"]["shrunk"])
        .filter(|s| !s.is_null())
        .collect();
    assert!(!shrunk.is_empty(), "{r}");
    assert!(
        shrunk.iter().all(|s| s["first_diff"]["path"] == "$.n"),
        "{r}"
    );
}
