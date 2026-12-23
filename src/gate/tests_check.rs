//! The project's tests: they pass, as many run as at the base, and none is newly ignored.

use super::Check;
use super::context::Context;
use super::project::cargo;

/// What `cargo test` ran, from its `test result:` lines (one per test binary and per doc-test).
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Counts {
    pub passed: usize,
    pub failed: usize,
    pub ignored: usize,
}

impl Counts {
    /// Tests that ran: ignored ones did not.
    pub fn run(&self) -> usize {
        self.passed + self.failed
    }
}

/// `test result: ok. 3 passed; 0 failed; 1 ignored; 0 measured; 0 filtered out; finished in 0.00s`
pub(super) fn count(text: &str) -> Counts {
    let mut total = Counts::default();
    for line in text.lines().filter_map(|l| l.strip_prefix("test result:")) {
        let number = |word: &str| {
            line.split(';')
                .find_map(|part| part.trim().strip_suffix(word))
                .and_then(|n| n.trim().rsplit(' ').next())
                .and_then(|n| n.parse::<usize>().ok())
                .unwrap_or(0)
        };
        total.passed += number(" passed");
        total.failed += number(" failed");
        total.ignored += number(" ignored");
    }
    total
}

/// `test a::b ... FAILED`
fn failed_tests(text: &str) -> Vec<String> {
    text.lines()
        .filter_map(|l| l.strip_prefix("test ")?.strip_suffix(" ... FAILED"))
        .map(String::from)
        .collect()
}

/// What the tests of the base ran. A base with no project ran none.
fn baseline(ctx: &Context) -> Result<Counts, String> {
    let Some(tree) = ctx.base_tree().clone()? else {
        return Ok(Counts::default());
    };
    if !tree.join("Cargo.toml").is_file() {
        return Ok(Counts::default());
    }
    let out = cargo(&tree, &["test"], Some(&ctx.base_target()));
    if let Some(e) = out.error {
        return Err(e);
    }
    // A base that did not compile ran nothing: that is the baseline, and the note says so.
    Ok(count(&out.text))
}

pub(super) fn tests(ctx: &Context) -> Check {
    if !ctx.dir.join("Cargo.toml").is_file() {
        return Check::not_checked("tests", "there is no Cargo.toml in the project folder");
    }
    let now = cargo(&ctx.dir, &["test"], None);
    if let Some(e) = now.error {
        return Check::not_checked("tests", e);
    }
    let after = count(&now.text);
    let before = match baseline(ctx) {
        Ok(b) => b,
        Err(e) => {
            return Check::not_checked(
                "tests",
                format!("could not count the tests of the base: {e}"),
            );
        }
    };
    let failing = failed_tests(&now.text);
    if !failing.is_empty() || (!now.ok && after.failed > 0) {
        let first = failing.first().map_or("see `cargo test`", String::as_str);
        return Check::fail("tests", format!("{} test(s) fail: {first}", failing.len().max(after.failed)))
            .fix("fix the port, not the test: a test that changed since the base is read by the next attempt")
            .facts(failing.iter().map(|t| format!("failing test {t}")))
            .details(failing);
    }
    if !now.ok {
        let last = now
            .text
            .lines()
            .rev()
            .find(|l| !l.trim().is_empty())
            .unwrap_or("");
        return Check::fail("tests", format!("`cargo test` fails: {last}"))
            .facts(["cargo test does not build".to_string()]);
    }
    compare(&before, &after)
}

/// The counts of the base against the counts now, once the tests build and pass.
pub(super) fn compare(before: &Counts, after: &Counts) -> Check {
    if after.run() < before.run() {
        return Check::fail(
            "tests",
            format!(
                "{} test(s) run, {} at the base: tests were deleted or skipped",
                after.run(),
                before.run()
            ),
        )
        .fix("put back the tests that were removed; fewer tests than the base is never green")
        .facts(["fewer tests than the base".to_string()]);
    }
    if after.ignored > before.ignored {
        return Check::fail(
            "tests",
            format!(
                "{} test(s) ignored, {} at the base",
                after.ignored, before.ignored
            ),
        )
        .fix("remove the new `#[ignore]`: an ignored test checks nothing")
        .facts(["newly ignored tests".to_string()]);
    }
    if after.run() == 0 {
        // Both ends ran nothing: green, but no test held the port, and the report must not read as a protection.
        return Check::pass(
            "tests",
            "NOTHING WAS PROTECTED: no test ran, at the base or now (0 tests); add tests of the behaviour",
        );
    }
    if before.run() == 0 {
        return Check::pass(
            "tests",
            format!(
                "NOTHING WAS PROTECTED: the base had no tests; {} run now, and none of them was there to hold the port",
                after.run()
            ),
        );
    }
    Check::pass(
        "tests",
        format!(
            "{} test(s) run, {} at the base; none ignored that was not",
            after.run(),
            before.run()
        ),
    )
}
