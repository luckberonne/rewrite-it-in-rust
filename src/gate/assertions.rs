//! The text of the tests against the base: assertions that were removed or loosened, tests that
//! were emptied, ignored or hidden behind a `cfg`, a `should_panic` that appeared. Counting tests
//! does not see any of it. Only what is new or stricter passes. The files the tests read are in
//! `expected`.

use super::Check;
use super::context::Context;
use super::loosened::{Change, canonical, compare, is_trivial};
use super::test_text::{TestFn, read, totals};
use std::collections::HashMap;

/// What was done to a test of the base, one line each. Without line numbers: the same problem is
/// the same text between attempts.
struct Problems {
    lines: Vec<String>,
}

impl Problems {
    fn add(&mut self, text: String) {
        self.lines.push(text);
    }
}

fn is_hiding(attr: &str) -> bool {
    attr.starts_with("#[cfg(") && attr != "#[cfg(test)]"
}

fn is_ignore(attr: &str) -> bool {
    attr == "#[ignore]"
        || attr.starts_with("#[ignore=")
        || attr.starts_with("#[ignore(")
        || (attr.starts_with("#[cfg_attr(") && attr.contains("ignore"))
}

/// The attributes that `now` has and `was` did not, as problems.
fn attributes(name: &str, was: &TestFn, now: &TestFn, out: &mut Problems) {
    for a in now.attrs.iter().filter(|a| !was.attrs.contains(a)) {
        if is_ignore(a) {
            out.add(format!("test {name} is ignored now ({a})"));
        } else if a.starts_with("#[should_panic") {
            out.add(format!("test {name} passes by panicking now ({a})"));
        } else if is_hiding(a) {
            out.add(format!(
                "test {name} is behind {a}: it may not build or run everywhere"
            ));
        }
    }
}

/// Assertions of `was` missing in `now`, paired with what stands in their place.
fn compare_assertions(
    name: &str,
    was: &TestFn,
    now: &TestFn,
    lost: (&HashMap<&str, usize>, &HashMap<&str, usize>),
    out: &mut Problems,
) {
    let mut left: Vec<&String> = now.asserts.iter().collect();
    let mut missing = Vec::new();
    for a in &was.asserts {
        let same = |b: &&String| canonical(b) == canonical(a);
        match left.iter().position(same) {
            Some(i) => {
                left.remove(i);
            }
            None => missing.push(a),
        }
    }
    // Moved to a helper or another test: nothing is gone while the project has as many as before.
    missing.retain(|a| lost.1.get(a.as_str()) < lost.0.get(a.as_str()));
    if missing.is_empty() {
        return;
    }
    if now.asserts.is_empty() || now.empty {
        let how = if now.empty {
            "emptied"
        } else {
            "has no assertion left"
        };
        out.add(format!("test {name} {how}: it had {}", was.asserts.len()));
        return;
    }
    for (n, a) in missing.iter().enumerate() {
        match left.get(n) {
            Some(b) => match compare(a, b) {
                Change::Stricter => {}
                Change::Loosened(how) => {
                    out.add(format!("test {name}: `{a}` became `{b}` ({how})"))
                }
                Change::Rewritten => out.add(format!(
                    "test {name}: `{a}` became `{b}`, and it cannot be shown to check as much"
                )),
            },
            None if now.dead.contains(a) => out.add(format!(
                "test {name}: `{a}` is still written but cannot run: it sits in `if false`, `cfg!`, a `#[cfg(..)]` or a closure that nothing calls"
            )),
            None => out.add(format!("test {name}: `{a}` was removed")),
        }
    }
    if now.let_ignored > was.let_ignored {
        out.add(format!(
            "test {name}: a `let _ =` was added where a result was checked"
        ));
    }
}

fn compare_test(
    was: &TestFn,
    now: &[&TestFn],
    lost: (&HashMap<&str, usize>, &HashMap<&str, usize>),
    out: &mut Problems,
) {
    let name = &was.name;
    let Some(n) = now
        .iter()
        .find(|t| t.file == was.file)
        .or_else(|| now.first())
    else {
        out.add(format!("test {name} ({}) was removed", was.file));
        return;
    };
    if !n.is_test {
        out.add(format!("{name} is no longer a test: its `#[test]` is gone"));
        return;
    }
    attributes(name, was, n, out);
    compare_assertions(name, was, n, lost, out);
    if n.early_returns > was.early_returns {
        out.add(format!(
            "test {name} leaves early with `return`: what follows does not run"
        ));
    }
}

const FIX_TESTS: &str = "put the tests and the files they read back as the base had them (`git checkout <base> -- <path>`): a test or an expected output that must change needs a person (commit it and use `gate --base <that commit>`, or a person runs `unit reopen` and pins again), and a file that the tests write belongs under target/";
const FIX_FILES: &str = "put it back, or if it must change: commit it and `gate --base <that commit>`; for a unit a person runs `unit reopen` and pins again";
const FIX_UNRECORDED: &str = "`git status`, then gate again (it records an unchanged file); else put it back, or commit it and `gate --base <that commit>`";

pub(super) fn assertions(ctx: &Context) -> Check {
    let before = match base_tests(ctx) {
        Ok(b) => b,
        Err(e) => {
            return Check::not_checked(
                "assertions",
                format!("could not read the tests of the base: {e}"),
            );
        }
    };
    let now = match read(&ctx.dir) {
        Ok(n) => n,
        Err(e) => {
            return Check::not_checked("assertions", format!("could not read the tests: {e}"));
        }
    };
    let tests_before: Vec<&TestFn> = before.iter().filter(|t| t.is_test).collect();
    let lost = (&totals(&before), &totals(&now));
    let mut found = Problems { lines: Vec::new() };
    for was in &tests_before {
        let same: Vec<&TestFn> = now.iter().filter(|t| t.name == was.name).collect();
        compare_test(was, &same, lost, &mut found);
    }
    let had = base_tree_count(ctx);
    if super::suppressed::shadows(&ctx.dir) > had {
        found.add("a `macro_rules!` takes the name of a standard assertion or panic: the tests call it instead of the real one".to_string());
    }
    let files = match super::expected::compare(ctx) {
        Ok(files) => files,
        Err(e) => {
            let e = format!("could not compare the files the tests read: {e}");
            return Check::not_checked("assertions", e);
        }
    };
    let asserted: usize = tests_before.iter().map(|t| t.asserts.len()).sum();
    // Short when only files changed: the summary clips a long line.
    let fix = match (found.lines.is_empty(), files.unrecorded) {
        (false, _) => FIX_TESTS,
        (true, false) => FIX_FILES,
        (true, true) => FIX_UNRECORDED,
    };
    found.lines.extend(files.changed);
    if !found.lines.is_empty() {
        let mut listed = found.lines.clone();
        listed.extend(files.unknown);
        return Check::fail(
            "assertions",
            format!(
                "{} change(s) make the tests check less: {}",
                found.lines.len(),
                found.lines[0]
            ),
        )
        .fix(fix)
        .facts(found.lines.clone())
        .details(found.lines)
        .listed(listed);
    }
    let trivial = trivial_new(&now, &before);
    let mut check = if tests_before.is_empty() {
        Check::pass(
            "assertions",
            "NOTHING WAS PROTECTED: the base had no tests, so there was no assertion to keep",
        )
        .unprotected()
    } else {
        Check::pass(
            "assertions",
            format!(
                "{} test(s) and {asserted} assertion(s) of the base are all still there, as strict",
                tests_before.len()
            ),
        )
    };
    if !trivial.is_empty() {
        check.reason.push_str(&format!(
            "; {} new assertion(s) are always true, listed",
            trivial.len()
        ));
    }
    if !files.unknown.is_empty() {
        check.reason.push_str(&format!(
            "; {} file(s) under a git filter not compared, listed",
            files.unknown.len()
        ));
    }
    check.listed(trivial.into_iter().chain(files.unknown))
}

/// New assertions that cannot fail: they pass whatever the code does.
fn trivial_new(now: &[TestFn], before: &[TestFn]) -> Vec<String> {
    let had = totals(before);
    now.iter()
        .flat_map(|t| t.asserts.iter().map(move |a| (t, a)))
        .filter(|(_, a)| is_trivial(a) && !had.contains_key(a.as_str()))
        .map(|(t, a)| {
            format!(
                "read {}:{}: `{a}` in {} cannot fail",
                t.file, t.line, t.name
            )
        })
        .collect()
}

/// Macros named like the standard assertions, at the base.
fn base_tree_count(ctx: &Context) -> usize {
    match ctx.base_tree() {
        Ok(Some(tree)) => super::suppressed::shadows(tree),
        _ => 0,
    }
}

/// The tests of the base. A base with no project had none.
fn base_tests(ctx: &Context) -> Result<Vec<TestFn>, String> {
    match ctx.base_tree().clone()? {
        Some(tree) => read(&tree),
        None => Ok(Vec::new()),
    }
}
