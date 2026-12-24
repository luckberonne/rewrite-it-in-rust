//! The original's own tests (pytest, jest, mocha, TAP, ctest), run against the port: they must
//! pass, none skipped, and as many as the original has. A suite that marks tests as expected to fail
//! can say how many in the contract.

use super::Check;
use super::context::Context;
use crate::contract::GateKeys;
use regex::Regex;
use std::process::{Command, Stdio};
use std::sync::LazyLock;
use std::time::{Duration, Instant};

/// A suite that has not ended by then is stuck, and the gate must end.
const LIMIT: Duration = Duration::from_secs(15 * 60);

/// What a test runner said about its run.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Summary {
    pub passed: usize,
    pub failed: usize,
    /// Skipped, not written yet, filtered out: they did not check anything.
    pub not_run: usize,
    /// Marked by the suite as expected to fail, and they did (`xfail`, a TAP `# TODO`).
    pub xfailed: usize,
    /// Marked as expected to fail, and they passed.
    pub xpassed: usize,
}

static WORDS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(\d+)\s+(passed|passing|failed|failing|errors?|skipped|pending|xfailed|xpassed|todo|deselected|ok|not ok)\b").expect("a fixed pattern")
});
static CTEST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"tests passed, (\d+) tests failed out of (\d+)").expect("a fixed pattern")
});
static PLAN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^1\.\.\d+\s*(#.*)?$").expect("a fixed pattern"));
static TAP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^(not ok|ok)\s+\d+(.*)$").expect("a fixed pattern"));

/// The numbers of the summary line of a runner, or `None` when it is not a format known here.
pub(super) fn summarize(text: &str) -> Option<Summary> {
    if let Some(c) = CTEST.captures(text) {
        let (failed, total): (usize, usize) = (c[1].parse().ok()?, c[2].parse().ok()?);
        return Some(Summary {
            passed: total.saturating_sub(failed),
            failed,
            not_run: text.matches("***Not Run").count() + text.matches("***Skipped").count(),
            ..Summary::default()
        });
    }
    if let Some(node) = node_spec(text) {
        return Some(node);
    }
    // A test name such as "two failed in 2 places" looks like a pytest total: a plan line says TAP.
    if PLAN.is_match(text) {
        return tap(text);
    }
    // pytest, jest, vitest and mocha print their totals on a line with these words.
    let line = text.lines().rev().find(|l| {
        let l = l.trim();
        (l.contains(" passed")
            || l.contains(" passing")
            || l.contains(" failed")
            || l.contains(" failing"))
            && (l.contains(" in ")
                || l.starts_with("Tests")
                || l.contains("passing")
                || l.contains(" failing"))
            || l.contains(" skipped") && l.contains(" in ")
    });
    if let Some(line) = line {
        let mut s = Summary::default();
        // Mocha prints passing, failing and pending on separate lines.
        let scope = if line.contains("passing") || line.contains("failing") {
            text
        } else {
            line
        };
        for m in WORDS.captures_iter(scope) {
            let n: usize = m[1].parse().ok()?;
            match &m[2] {
                "passed" | "passing" => s.passed += n,
                "xfailed" => s.xfailed += n,
                "xpassed" => s.xpassed += n,
                "failed" | "failing" | "error" | "errors" => s.failed += n,
                _ => s.not_run += n,
            }
        }
        // A line with words but no count is a test name, not a total.
        if s != Summary::default() {
            return Some(s);
        }
    }
    tap(text)
}

static NODE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\u{2139}\s+(pass|fail|cancelled|skipped|todo)\s+(\d+)\s*$")
        .expect("a fixed pattern")
});

/// The totals that `node --test` prints under its `spec` reporter: `ℹ pass 2`.
fn node_spec(text: &str) -> Option<Summary> {
    let mut found = false;
    let mut s = Summary::default();
    for m in NODE.captures_iter(text) {
        found = true;
        let n: usize = m[2].parse().ok()?;
        match &m[1] {
            "pass" => s.passed += n,
            "fail" | "cancelled" => s.failed += n,
            // It ran, and node does not say how it ended.
            "todo" => s.xfailed += n,
            _ => s.not_run += n,
        }
    }
    found.then_some(s)
}

/// TAP: one `ok` or `not ok` line per test, and a plan `1..N` that says how many there are.
fn tap(text: &str) -> Option<Summary> {
    let found: Vec<_> = TAP.captures_iter(text).collect();
    if found.is_empty() {
        return None;
    }
    let mut s = Summary::default();
    for t in found {
        let rest = t[2].to_lowercase();
        if rest.contains("# skip") {
            s.not_run += 1;
        } else if rest.contains("# todo") {
            if &t[1] == "ok" {
                s.xpassed += 1;
            } else {
                s.xfailed += 1;
            }
        } else if &t[1] == "ok" {
            s.passed += 1;
        } else {
            s.failed += 1;
        }
    }
    Some(s)
}

#[cfg(not(windows))]
fn shell(line: &str) -> Command {
    let mut c = Command::new("sh");
    c.args(["-c", line]);
    c
}

#[cfg(windows)]
fn shell(line: &str) -> Command {
    let mut c = Command::new("cmd");
    std::os::windows::process::CommandExt::raw_arg(&mut c, format!("/D /S /C \"{line}\""));
    c
}

/// Output of the command, and whether it exited 0.
fn run(ctx: &Context, line: &str) -> Result<(bool, String), String> {
    let mut child = shell(line)
        .current_dir(&ctx.dir)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("cannot run `{line}`: {e}"))?;
    // The output is read on other threads: a full pipe would stop the suite.
    let read = |p: Option<Box<dyn std::io::Read + Send>>| {
        std::thread::spawn(move || {
            let mut s = String::new();
            if let Some(mut p) = p {
                let mut bytes = Vec::new();
                let _ = p.read_to_end(&mut bytes);
                s = String::from_utf8_lossy(&bytes).into_owned();
            }
            s
        })
    };
    let out = read(
        child
            .stdout
            .take()
            .map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
    );
    let err = read(
        child
            .stderr
            .take()
            .map(|p| Box::new(p) as Box<dyn std::io::Read + Send>),
    );
    let started = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() > LIMIT => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(format!(
                    "`{line}` did not end in {} minutes",
                    LIMIT.as_secs() / 60
                ));
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(50)),
            Err(e) => return Err(e.to_string()),
        }
    };
    let text = format!(
        "{}{}",
        out.join().unwrap_or_default(),
        err.join().unwrap_or_default()
    );
    Ok((status.success(), text))
}

pub(super) fn original_tests(ctx: &Context) -> Check {
    let Some(line) = &ctx.keys.original_tests else {
        let mut c = Check::pass(
            "original_tests",
            "`original_tests` is not set in [gate]: the original's own tests were not run against the port",
        );
        c.status = super::Status::NotApplicable;
        return c;
    };
    let (ok, text) = match run(ctx, line) {
        Ok(r) => r,
        Err(e) => return Check::not_checked("original_tests", e),
    };
    let Some(s) = summarize(&text) else {
        return Check::not_checked(
            "original_tests",
            format!("could not read how many tests `{line}` ran: it prints no pytest, jest, mocha, TAP or ctest summary"),
        )
        .fix("make the command print one of those summaries, or run the suite with a reporter that does");
    };
    if let Some((reason, fix, fact)) = problem(&s, ok, &ctx.keys) {
        return Check::fail("original_tests", reason).fix(fix).facts([fact]);
    }
    let count = match ctx.keys.original_tests_count {
        Some(n) => format!("of {n}"),
        None => {
            "(`original_tests_count` is not set: nothing says how many there should be)".to_string()
        }
    };
    let expected = match s.xfailed + s.xpassed {
        0 => String::new(),
        n => format!(
            "; {n} that the suite expects to fail, as declared ({} failed, {} passed)",
            s.xfailed, s.xpassed
        ),
    };
    Check::pass(
        "original_tests",
        format!(
            "{} test(s) of the original pass against the port {count}{expected}",
            s.passed
        ),
    )
}

/// What is wrong with the run, what to do about it, and the same without numbers.
fn problem(s: &Summary, ok: bool, keys: &GateKeys) -> Option<(String, String, String)> {
    let said = |reason: String, fix: &str, fact: &str| Some((reason, fix.into(), fact.into()));
    let marked = s.xfailed + s.xpassed;
    let ran = s.passed + s.failed + marked;
    if !ok || s.failed > 0 {
        let how = if ok {
            ""
        } else {
            " (the command exits with an error)"
        };
        return said(
            format!(
                "{} test(s) of the original fail against the port{how}",
                s.failed
            ),
            "fix the port: the original's tests are the contract, and they are not edited",
            "original tests fail",
        );
    }
    if s.not_run > 0 {
        return said(
            format!(
                "{} test(s) of the original are skipped: they check nothing",
                s.not_run
            ),
            "run them: a skipped test cannot pass",
            "original tests skipped",
        );
    }
    match keys.original_tests_expected_failures {
        // One that passes although it was expected to fail did check something.
        None if s.xfailed > 0 => {
            return said(
                format!(
                    "{} test(s) of the original fail as the suite expects, and the contract does not say so",
                    s.xfailed
                ),
                "run the suite against the original: if it expects the same number to fail there, a person sets `original_tests_expected_failures` in [gate], in the commit that pins the cases",
                "original tests expected to fail",
            );
        }
        Some(n) if marked != n => {
            return said(
                format!(
                    "the suite expects {marked} test(s) to fail, the contract says {n} (`original_tests_expected_failures`)"
                ),
                "the original's tests are not edited: the ones marked as expected to fail are the ones the original has",
                "another number of original tests expected to fail",
            );
        }
        _ => {}
    }
    if ran == 0 {
        return said(
            "no test of the original ran".into(),
            "the command must run the suite against the port",
            "no original test ran",
        );
    }
    match keys.original_tests_count {
        Some(n) if ran < n => said(
            format!("{ran} test(s) of the original ran, it has {n}"),
            "run all of them",
            "fewer original tests than it has",
        ),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(passed: usize, failed: usize, not_run: usize) -> Option<Summary> {
        Some(Summary {
            passed,
            failed,
            not_run,
            ..Summary::default()
        })
    }

    /// With tests that are expected to fail: how many did, and how many passed.
    fn x(of: Option<Summary>, xfailed: usize, xpassed: usize) -> Option<Summary> {
        of.map(|s| Summary {
            xfailed,
            xpassed,
            ..s
        })
    }

    #[test]
    fn expected_failures_are_what_the_contract_declares() {
        let keys = |declared: Option<usize>, count: Option<usize>| GateKeys {
            original_tests_expected_failures: declared,
            original_tests_count: count,
            ..GateKeys::default()
        };
        let fact = |text: &str, keys: &GateKeys| {
            problem(&summarize(text).unwrap(), true, keys).map(|(_, _, fact)| fact)
        };
        let run = "== 5 passed, 1 xfailed, 1 xpassed in 0.12s ==\n";
        assert_eq!(fact(run, &keys(Some(2), Some(7))), None);
        for (text, declared, count, wanted) in [
            (run, None, None, "original tests expected to fail"),
            // One more or one less than the original has.
            (run, Some(1), None, "another number"),
            (run, Some(3), None, "another number"),
            (run, Some(2), Some(8), "fewer original tests"),
            ("== 5 passed in 0.1s ==\n", Some(2), None, "another number"),
            // A skip is never an expected failure.
            (
                "== 5 passed, 2 skipped in 0.1s ==\n",
                Some(2),
                None,
                "skipped",
            ),
            (
                "== 5 passed, 2 xfailed, 1 failed in 0.1s ==\n",
                Some(2),
                None,
                "tests fail",
            ),
        ] {
            let got = fact(text, &keys(declared, count)).unwrap_or_default();
            assert!(got.contains(wanted), "{text}: {got}");
        }
        let passed = "== 5 passed, 1 xpassed in 0.1s ==\n";
        assert_eq!(fact(passed, &keys(None, None)), None);
    }

    #[test]
    fn reads_the_summary_of_each_runner() {
        assert_eq!(
            summarize("====== 5 passed, 1 skipped, 1 xfailed in 0.12s ======\n"),
            x(s(5, 0, 1), 1, 0)
        );
        assert_eq!(summarize("3 failed, 2 passed in 1.00s\n"), s(2, 3, 0));
        assert_eq!(
            summarize("Tests:       1 skipped, 2 todo, 3 passed, 6 total\n"),
            s(3, 0, 3)
        );
        assert_eq!(
            summarize("  4 passing (10ms)\n  1 failing\n  2 pending\n"),
            s(4, 1, 2)
        );
        assert_eq!(
            summarize("1..3\nok 1 - a\nnot ok 2 - b\nok 3 - c # SKIP slow\n"),
            s(1, 1, 1)
        );
        assert_eq!(
            summarize("100% tests passed, 0 tests failed out of 7\n"),
            s(7, 0, 0)
        );
        assert_eq!(summarize("hello\n"), None);
    }

    /// Output of `node --test` (Node 22, not a terminal) and of `prove -v`, as they were printed.
    #[test]
    fn reads_the_tap_that_node_and_prove_print() {
        let node = "# Subtest: one\nok 1 - one\n# Subtest: skipped\nok 2 - skipped # SKIP\n# Subtest: todo\nok 3 - todo # TODO\n# Subtest: bad\nnot ok 4 - bad\n1..4\n# tests 4\n# suites 0\n# pass 1\n# fail 1\n# cancelled 0\n# skipped 1\n# todo 1\n";
        assert_eq!(summarize(node), x(s(1, 1, 1), 0, 1));
        let prove = "p/t.t ..\n1..3\nok 1 - one\nok 2 - two failed in 2 places\nnot ok 3 - todo test # TODO later\n#   Failed (TODO) test 'todo test'\nok\nAll tests successful.\nFiles=1, Tests=3,  0 wallclock secs\nResult: PASS\n";
        assert_eq!(summarize(prove), x(s(2, 0, 0), 1, 0));
        let spec = "\u{2714} one (0.6ms)\n\u{fe63} skipped (0.07ms) # SKIP\n\u{2139} tests 3\n\u{2139} suites 0\n\u{2139} pass 1\n\u{2139} fail 1\n\u{2139} cancelled 0\n\u{2139} skipped 1\n\u{2139} todo 0\n";
        assert_eq!(summarize(spec), s(1, 1, 1));
        // The word "passed" in a name is not a total either.
        assert_eq!(summarize("ok 1 - it passed in 3 ms\n"), s(1, 0, 0));
    }
}
