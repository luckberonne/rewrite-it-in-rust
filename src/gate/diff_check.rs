//! `diff --fuzz` over the whole contract, and whether that run compared anything.

use super::Check;
use super::context::Context;
use super::project::Built;
use crate::diff::DiffReport;

/// The run, or the check that says why there is none.
fn report<'a>(ctx: &'a Context, id: &'static str) -> Result<&'a DiffReport, Box<Check>> {
    // A build that failed leaves the last good binary behind, and diff would judge that one.
    if let Built::Failed(_) = ctx.built() {
        return Err(Box::new(
            Check::not_checked(
                id,
                "the build failed, so the port to compare is not the code you have",
            )
            .fix("fix the build first"),
        ));
    }
    match ctx.diff() {
        Ok(r) => Ok(r),
        Err(e) => Err(Box::new(
            Check::not_checked(id, format!("`diff` could not run: {e}"))
                .fix("fix the contract's commands, or run `cargo riir diff` to see why"),
        )),
    }
}

pub(super) fn diff(ctx: &Context) -> Check {
    let mut check = featured(ctx);
    if let Ok(r) = report(ctx, "diff") {
        check.listed.extend(notes(r, ""));
    }
    super::default_build::also(ctx, check)
}

/// `diff` of the build the gate made, with the features of the contract.
fn featured(ctx: &Context) -> Check {
    let r = match report(ctx, "diff") {
        Ok(r) => r,
        Err(check) => return *check,
    };
    if r.failed == 0 && r.known == 0 && r.partial.is_none() {
        let fuzz = r.fuzz.as_ref().map_or(0, |f| f.generated);
        return Check::pass(
            "diff",
            format!(
                "{} of {} cases match, {fuzz} of them generated inputs{}{}",
                r.matched,
                r.total,
                from_each(r),
                accepted(r)
            ),
        );
    }
    if r.failed == 0 {
        let known = r
            .known_failures
            .as_ref()
            .map_or(r.known, |k| k.listed.max(r.known));
        return Check::fail(
            "diff",
            format!("{known} case(s) are listed as known failures: that is not parity yet"),
        )
        .fix("fix them, then `cargo riir diff --update-known` takes them off the list")
        .facts([format!(
            "known failures {}",
            if known > 0 { "remain" } else { "partial" }
        )]);
    }
    let how: Vec<String> = r
        .groups
        .iter()
        .map(|g| {
            format!(
                "{} ({} case(s); e.g. {})",
                g.failure.how, g.cases, g.example
            )
        })
        .collect();
    let ways = r.groups.len();
    let cannot_start = r
        .groups
        .iter()
        .all(|g| g.failure.how.contains("new: can't run"));
    let first = r.groups.first().map_or("", |g| g.failure.how.as_str());
    Check::fail(
        "diff",
        format!(
            "{} of {} cases differ, in {ways} way(s): {first}",
            r.failed, r.total
        ),
    )
    .fix(if cannot_start {
        "the port's command does not start in any case: check `new` in riir.toml points at a binary that exists (a `CARGO_TARGET_DIR` or `build.target-dir` puts it somewhere else than ./target)".to_string()
    } else {
        format!(
            "replay with `{}`; the worst way to fail is first",
            ctx.replay(ctx.seed())
        )
    })
    .facts(r.groups.iter().map(|g| format!("failure {}", g.failure.id)))
    .details(how)
}

/// Said next to the count when there is a generator: how many inputs are its own, as the
/// mutations of the corpus make the total large however few it has.
fn from_each(r: &DiffReport) -> String {
    let generator = r.fuzz.as_ref().and_then(|f| f.generator.as_ref());
    generator.map_or_else(String::new, |g| {
        let asked = g.asked.map_or_else(String::new, |n| {
            format!("; the generator was asked for {n} and repeats itself")
        });
        format!(
            " ({} from the generator, {} mutated from the corpus{asked})",
            g.inputs, g.mutated
        )
    })
}

/// What `diff` says about cases that ran together, when they did.
pub(super) fn notes<'a>(r: &'a DiffReport, of: &'a str) -> impl Iterator<Item = String> + 'a {
    let lines = r.parallel.iter().flat_map(|p| p.lines());
    lines.map(move |line| format!("{of}{line}"))
}

fn accepted(r: &DiffReport) -> String {
    match r.accepted {
        0 => String::new(),
        n => format!(", {n} accepted difference(s) of the contract"),
    }
}

/// "Green" from a run that compared nothing, or only part, proves nothing.
pub(super) fn compared(ctx: &Context) -> Check {
    let r = match report(ctx, "compared") {
        Ok(r) => r,
        Err(check) => return *check,
    };
    if ctx.recorded() {
        return Check::not_checked(
            "compared",
            "the contract compares with a recording, so no input could be fuzzed: only the recorded cases ran",
        )
        .fix("fuzz where the original runs, or declare `compared` not applicable in [[gate.skip]] with the reason");
    }
    let problem = if let Some(p) = &r.partial {
        format!("only {}", p.text())
    } else if r.total == 0 {
        "the contract has no cases".to_string()
    } else if r.nothing_compared {
        "both programs fail on every case: a wrong path or flag makes any two programs agree"
            .to_string()
    } else if r.only_exit_codes {
        "no case printed anything: only exit codes were compared".to_string()
    } else if r.matched + r.accepted == 0 && r.failed == 0 {
        "no case matched".to_string()
    } else if r.fuzz.as_ref().is_none_or(|f| f.generated == 0) {
        "`--fuzz` made no inputs: the contract has no corpus to mutate and no `[diff.fuzz] generator`".to_string()
    } else {
        let fuzz = r.fuzz.as_ref().map_or(0, |f| f.generated);
        return Check::pass(
            "compared",
            format!(
                "the whole contract ran, {} cases and {fuzz} generated inputs",
                r.total.saturating_sub(fuzz)
            ),
        );
    };
    Check::fail("compared", problem.clone())
        .fix("make the contract compare real output: cases that print, and inputs to mutate")
        .facts([problem])
}
