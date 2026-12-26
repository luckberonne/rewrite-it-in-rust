//! The project's tests: they pass, as many run as at the base, and none is newly ignored.

use super::Check;
use super::context::Context;
use super::features;
use super::project::cargo;

/// What `cargo test` ran, from its `test result:` lines (one per test binary and per doc-test).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Counts {
    pub passed: usize,
    pub failed: usize,
    pub ignored: usize,
}

impl Counts {
    fn add(&mut self, other: &Counts) {
        self.passed += other.passed;
        self.failed += other.failed;
        self.ignored += other.ignored;
    }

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

/// Did cargo stop before it built a thing, for a crate that it could not get? Once it builds, the
/// words can be of a test.
fn lacks_crates(text: &str) -> bool {
    let builds = ["Compiling ", "Finished ", "Running ", "Checking "];
    if text
        .lines()
        .any(|l| builds.iter().any(|b| l.trim_start().starts_with(b)))
    {
        return false;
    }
    let signs = [
        "--offline",
        "failed to download",
        "network failure",
        "failed to select a version",
    ];
    signs.iter().any(|s| text.contains(s))
}

/// What the tests of the base ran, for each build of [`features::builds`]. `None`: the base has no
/// such build (the port added the feature). A base with no project ran none.
fn baseline(ctx: &Context, every: &[&str]) -> Result<Vec<Option<Counts>>, String> {
    let builds = features::builds(&ctx.keys.features);
    let none = || vec![Some(Counts::default()); builds.len()];
    let Some(tree) = ctx.base_tree().clone()? else {
        return Ok(none());
    };
    if !tree.join("Cargo.toml").is_file() {
        return Ok(none());
    }
    let mut each = Vec::new();
    for flags in &builds {
        let mut args = vec!["test"];
        args.extend(every);
        args.extend(flags.iter().map(String::as_str));
        let out = cargo(&tree, &args, Some(&ctx.base_target()));
        if let Some(e) = out.error {
            return Err(e);
        }
        // Without its crates nobody knows how many tests it has, and none is not the answer.
        if !out.ok && lacks_crates(&out.text) {
            return Err("cargo could not get the crates it needs".into());
        }
        // A base that did not compile ran nothing: that is the baseline, and the note says so.
        let ran = count(&out.text);
        each.push((out.ok || flags.is_empty() || ran.run() > 0).then_some(ran));
    }
    Ok(each)
}

pub(super) fn tests(ctx: &Context) -> Check {
    judge(ctx, false)
}

/// The same for a new pin, which comes before the port: a test may fail, but as many have to run
/// as at the base and none may be newly ignored.
pub(super) fn held(ctx: &Context) -> Check {
    judge(ctx, true)
}

fn judge(ctx: &Context, may_fail: bool) -> Check {
    if !ctx.dir.join("Cargo.toml").is_file() {
        return Check::not_checked("tests", "there is no Cargo.toml in the project folder");
    }
    // The default build first and the features last, so that what stays in `target/` is theirs.
    let mut after = Vec::new();
    let (mut failing, mut failed, mut broken) = (Vec::new(), 0, None);
    // Without it cargo stops at the first binary that fails, and the rest is not counted.
    let every: &[&str] = if may_fail { &["--no-fail-fast"] } else { &[] };
    for flags in features::builds(&ctx.keys.features) {
        let mut args = vec!["test"];
        args.extend(every);
        args.extend(flags.iter().map(String::as_str));
        let now = cargo(&ctx.dir, &args, None);
        if let Some(e) = now.error {
            return Check::not_checked("tests", e);
        }
        let ran = count(&now.text);
        failing.extend(failed_tests(&now.text));
        failed += ran.failed;
        if !now.ok {
            let last = now.text.lines().rev().find(|l| !l.trim().is_empty());
            broken = Some(last.unwrap_or("").to_string());
        }
        after.push(ran);
    }
    failing.sort();
    failing.dedup();
    let before = match baseline(ctx, every) {
        Ok(b) => b,
        Err(e) => {
            return Check::not_checked(
                "tests",
                format!("could not count the tests of the base: {e}"),
            );
        }
    };
    if !may_fail && (!failing.is_empty() || (broken.is_some() && failed > 0)) {
        let first = failing.first().map_or("see `cargo test`", String::as_str);
        return Check::fail("tests", format!("{} test(s) fail: {first}", failing.len().max(failed)))
            .fix("fix the port, not the test: a test that changed since the base is read by the next attempt")
            .facts(failing.iter().map(|t| format!("failing test {t}")))
            .details(failing);
    }
    if let Some(last) = broken.filter(|_| !may_fail || failed == 0) {
        return Check::fail("tests", format!("`cargo test` fails: {last}"))
            .facts(["cargo test does not build".to_string()]);
    }
    each_build(&before, &after)
}

/// Each build against the same build of the base: code for `not(feature = "…")` is in one only,
/// so the sum of the builds says nothing.
fn each_build(before: &[Option<Counts>], after: &[Counts]) -> Check {
    let (mut was, mut is) = (Counts::default(), Counts::default());
    let plain = before.first().and_then(Option::as_ref);
    for (base, now) in before.iter().zip(after) {
        // A build that the base did not have can still have ignored what the default one runs.
        let floor = base.as_ref().map(|b| (b.run(), b.ignored));
        let (run, ignored) = floor.unwrap_or((0, plain.map_or(0, |p| p.ignored)));
        let held = Counts {
            passed: run,
            failed: 0,
            ignored,
        };
        let check = compare(&held, now);
        if check.status.blocks() {
            return check;
        }
        if let Some(base) = base {
            was.add(base);
            is.add(now);
        }
    }
    let added: usize = before
        .iter()
        .zip(after)
        .filter(|(base, _)| base.is_none())
        .map(|(_, now)| now.run())
        .sum();
    let mut check = compare(&was, &is);
    if added > 0 {
        check.reason = format!(
            "{}; {added} more in the build with the feature(s), which the base did not have",
            check.reason
        );
    }
    check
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
        )
        .unprotected();
    }
    if before.run() == 0 {
        return Check::pass(
            "tests",
            format!(
                "NOTHING WAS PROTECTED: the base had no tests; {} run now, and none of them was there to hold the port",
                after.run()
            ),
        )
        .unprotected();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_base_without_its_crates_is_not_one_without_tests() {
        assert!(lacks_crates(
            "failed to select a version for `itoa` which could resolve this conflict"
        ));
        assert!(!lacks_crates("error[E0425]: cannot find value `x`"));
        assert!(!lacks_crates(
            "    Finished `test` profile\n     Running a\nusage: port [--offline] FILE"
        ));
    }
}
