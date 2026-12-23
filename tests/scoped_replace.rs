//! End-to-end: `[[diff.replace]]` for some cases or outputs only, and numbered masks.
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
    /// Each case prints its `.old` file as the original and its `.new` file as the port, to stdout
    /// and (when `both`) to stderr.
    fn new(name: &str, cases: &[(&str, &str, &str)], both: bool, rest: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("riir-scoped-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        for (case, old, new) in cases {
            std::fs::create_dir_all(dir.join("in")).unwrap();
            std::fs::create_dir_all(dir.join("data")).unwrap();
            std::fs::write(dir.join("in").join(case), format!("{case}\n")).unwrap();
            std::fs::write(dir.join("data").join(format!("{case}.old")), old).unwrap();
            std::fs::write(dir.join("data").join(format!("{case}.new")), new).unwrap();
        }
        let show = |side: &str| {
            let cat = format!("cat data/$(cat {{}}).{side}");
            if both {
                format!("{cat}; {cat} >&2")
            } else {
                cat
            }
        };
        let toml = format!(
            "[diff]\nold = '''{}'''\nnew = '''{}'''\ninputs = [\"in\"]\n{rest}\n",
            show("old"),
            show("new")
        );
        std::fs::write(dir.join("riir.toml"), toml).unwrap();
        Project(dir)
    }

    fn report(&self) -> (Option<i32>, Value) {
        let out = riir(&self.0, &["--json"]);
        let json = serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
        (out.status.code(), json)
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

fn ok(r: &Value) -> Vec<bool> {
    let cases = r["cases"].as_array().unwrap();
    cases.iter().map(|c| c["ok"].as_bool().unwrap()).collect()
}

const MASK: &str = "[[diff.replace]]\npattern = '\\d+ ms'\nwith = '<ms>'\n";

#[test]
fn a_mask_for_one_case_leaves_the_others_alone() {
    let cases = [
        ("a", "took 5 ms\n", "took 9 ms\n"),
        ("b", "took 5 ms\n", "took 9 ms\n"),
    ];
    let all = Project::new("all", &cases, false, MASK);
    assert_eq!(ok(&all.report().1), [true, true]);

    let scoped = format!("{MASK}case = 'in/a'\n");
    let one = Project::new("one", &cases, false, &scoped);
    let (code, r) = one.report();
    assert_eq!((code, ok(&r)), (Some(1), vec![true, false]), "{r}");
    // It is in the rules, with where it applies.
    let rules = r["comparison"]["rules"].to_string();
    assert!(rules.contains(r"replace `\\d+ ms` in in/a"), "{rules}");
}

#[test]
fn a_mask_for_one_output_leaves_the_others_alone() {
    let cases = [("a", "took 5 ms\n", "took 9 ms\n")];
    let strict = "stderr = 'strict'\n";
    let stderr = format!("{strict}{MASK}output = 'stderr'\n");
    let (code, r) = Project::new("err", &cases, true, &stderr).report();
    // Stdout still differs.
    assert_eq!((code, ok(&r)), (Some(1), vec![false]), "{r}");
    let stdout = format!("{strict}{MASK}output = 'stdout'\n");
    let (_, r) = Project::new("out", &cases, true, &stdout).report();
    assert_eq!(ok(&r), [false], "{r}");
    let both = format!("{strict}{MASK}output = 'stdout'\n{MASK}output = 'stderr'\n");
    let (code, r) = Project::new("both", &cases, true, &both).report();
    assert_eq!((code, ok(&r)), (Some(0), vec![true]), "{r}");
}

#[test]
fn an_entry_that_covers_nothing_is_a_typo() {
    let cases = [("a", "took 5 ms\n", "took 9 ms\n")];
    let rest = format!("{MASK}{MASK}case = 'in/typo'\n{MASK}output = 'stderr'\n");
    let (_, r) = Project::new("typo", &cases, false, &rest).report();
    let unused = r["unused_replace"].to_string();
    assert!(unused.contains(r"\\d+ ms in in/typo"), "{unused}");
    assert!(unused.contains(r"\\d+ ms in stderr"), "{unused}");
    assert_eq!(r["unused_replace"].as_array().unwrap().len(), 2, "{unused}");
}

const ID: &str = "[[diff.replace]]\npattern = 'id-\\d+'\nwith = '<id>'\nnumbered = true\n";

#[test]
fn numbered_masks_keep_the_identity() {
    let cases = [
        // The same ids, renamed.
        ("a", "id-7 id-9 id-7\n", "id-1 id-2 id-1\n"),
        // Crossed: the port repeats an id where the original has two.
        ("b", "id-7 id-9 id-7\n", "id-1 id-1 id-2\n"),
        // All different, or all equal.
        ("c", "id-7 id-9\n", "id-3 id-3\n"),
    ];
    let (code, r) = Project::new("numbered", &cases, false, ID).report();
    assert_eq!((code, ok(&r)), (Some(1), vec![true, false, false]), "{r}");
    let shown = r["cases"][1]["first_diff"].to_string();
    assert!(
        shown.contains("<id-1>") && shown.contains("<id-2>"),
        "{shown}"
    );
    // A plain mask hides all of it.
    let plain = ID.replace("numbered = true\n", "");
    let (code, r) = Project::new("plain", &cases, false, &plain).report();
    assert_eq!((code, ok(&r)), (Some(0), vec![true, true, true]), "{r}");
}

#[test]
fn numbers_run_through_all_the_outputs_of_a_case() {
    // stdout then stderr: the port's second id on stderr is the first one on stdout.
    let cases = [("a", "id-7\n", "id-4\n")];
    let rest = format!("stderr = 'strict'\n{ID}");
    let (code, r) = Project::new("shared", &cases, true, &rest).report();
    assert_eq!((code, ok(&r)), (Some(0), vec![true]), "{r}");
    // Each case counts from one.
    let cases = [("a", "id-7\n", "id-4\n"), ("b", "id-8\n", "id-5\n")];
    let (code, r) = Project::new("fresh", &cases, false, ID).report();
    assert_eq!((code, ok(&r)), (Some(0), vec![true, true]), "{r}");
}

#[test]
fn a_numbered_mask_is_in_the_evidence() {
    let cases = [("a", "id-7 id-9 id-7\n", "id-1 id-2 id-1\n")];
    let (_, r) = Project::new("evidence", &cases, false, ID).report();
    let comparison = &r["comparison"];
    assert_eq!(
        comparison["rules"][0]["rule"], r"replace `id-\d+`",
        "{comparison}"
    );
    assert_eq!(comparison["rules"][0]["needed_by"], 1, "{comparison}");
    // Changing any digit of an id is noticed, the ones that make two ids the same included.
    let planted = &comparison["planted"];
    assert!(planted["noticed"].as_u64().unwrap() > 0, "{planted}");
}

#[test]
fn the_suggested_mask_covers_where_the_change_was_seen() {
    let dir = std::env::temp_dir().join(format!("riir-scoped-suggest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    std::fs::write(dir.join("in/a"), "a\n").unwrap();
    std::fs::write(dir.join("in/b"), "b\n").unwrap();
    // A pid in stdout of the case `a`.
    let cmd = "if [ $(cat {}) = a ]; then echo pid $$; else echo same; fi";
    let toml = format!("[diff]\nold = '''{cmd}'''\nnew = '''{cmd}'''\ninputs = [\"in\"]\n");
    std::fs::write(dir.join("riir.toml"), toml).unwrap();
    let project = Project(dir);
    let (_, r) = project.report();
    let found = &r["suggested_replace"][0];
    assert_eq!(found["only_case"], "in/a", "{r}");
    assert_eq!(found["only_output"], "stdout", "{r}");
    let out = riir(&project.0, &[]);
    let text = String::from_utf8_lossy(&out.stdout);
    assert!(text.contains("case = \"in/a\""), "{text}");
    assert!(text.contains("output = \"stdout\""), "{text}");
}

#[test]
fn bad_limits_are_refused() {
    let cases = [("a", "x\n", "x\n")];
    let group = "[[diff.replace]]\npattern = '(id)'\nwith = '<$1>'\nnumbered = true\n";
    let project = Project::new("group", &cases, false, group);
    let out = riir(&project.0, &[]);
    let text = String::from_utf8_lossy(&out.stderr).into_owned();
    assert_eq!(out.status.code(), Some(2), "{text}");
    assert!(text.contains("is numbered"), "{text}");
    for (extra, message) in [
        ("case = ' '\n", "`case` is empty"),
        ("output = ''\n", "`output` is empty"),
        ("when = 'x'\n", "unknown field `when`"),
    ] {
        let rest = format!("{MASK}{extra}");
        let project = Project::new("bad", &cases, false, &rest);
        let out = riir(&project.0, &[]);
        let text = String::from_utf8_lossy(&out.stderr).into_owned();
        assert_eq!(out.status.code(), Some(2), "{text}");
        assert!(text.contains(message), "{message}: {text}");
    }
}

#[test]
fn an_accepted_difference_is_pinned_under_the_numbers() {
    let cases = [("a", "id-7 id-9 id-7\n", "id-1 id-1 id-2\n")];
    let project = Project::new("pinned", &cases, false, ID);
    let pinned = project.report().1["cases"][0]["difference"].to_string();
    let accept = format!("[[diff.accept]]\ncase = 'in/a'\nreason = 'ids'\ndifference = {pinned}\n");
    let toml = std::fs::read_to_string(project.0.join("riir.toml")).unwrap();
    std::fs::write(project.0.join("riir.toml"), format!("{toml}{accept}")).unwrap();
    assert_eq!(project.report().0, Some(0));
    // The same ids in another spelling are the same difference; another crossing is not.
    std::fs::write(project.0.join("data/a.new"), "id-4 id-4 id-8\n").unwrap();
    assert_eq!(project.report().0, Some(0));
    std::fs::write(project.0.join("data/a.new"), "id-4 id-5 id-5\n").unwrap();
    assert_eq!(project.report().0, Some(1));
}
