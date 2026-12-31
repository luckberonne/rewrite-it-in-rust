//! `diff --fuzz` over the whole contract, and whether that run compared anything.

use super::context::Context;
use super::project::Built;
use super::{Check, Example};
use crate::contract::{self, Overrides};
use crate::diff::{self, CaseResult, DiffReport, never_ran_fix};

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
    let mut check = pinned_fuzz(ctx, featured(ctx));
    if let Ok(r) = report(ctx, "diff") {
        check.listed.extend(not_compared(r, ""));
        check.listed.extend(notes(r, ""));
    }
    super::default_build::also(ctx, check)
}

/// A pass with a `[diff.fuzz]` that changed since the pin holds with the one of the pin too.
fn pinned_fuzz(ctx: &Context, now: Check) -> Check {
    if now.status.blocks() {
        return now;
    }
    let Some(pinned) = ctx.pinned_fuzz() else {
        return now;
    };
    const FIX: &str = "put `[diff.fuzz]` back as the base has it and run `cargo riir diff --fuzz` to see the cases; new options for --fuzz go in the commit that pins the cases";
    let run = || {
        let mut opts = contract::resolve(Overrides {
            config: Some(ctx.contract.clone()),
            fuzz: ctx.req.fuzz,
            seed: ctx.seed(),
            jobs: ctx.req.jobs,
            ..Overrides::default()
        })?;
        pinned.put(&mut opts);
        diff::run(&opts)
    };
    let r = match run() {
        Ok(r) => r,
        Err(e) => {
            let why = "the `[diff.fuzz]` of the base was not run";
            return Check::not_checked("diff", format!("{why}: {e:#}"))
                .fix(FIX)
                .facts([why.to_string()]);
        }
    };
    if r.failed + r.known == 0 && r.partial.is_none() {
        let mut check = now;
        check.reason = format!(
            "{}; they match with the `[diff.fuzz]` of the base too",
            check.reason
        );
        return check;
    }
    let first = r.groups.first().map_or_else(
        || "not every case was compared".to_string(),
        |g| g.failure.how.clone(),
    );
    Check::fail(
        "diff",
        format!(
            "with the `[diff.fuzz]` of the base, {} of {} cases differ: {first}. The one of now hides it",
            r.failed + r.known,
            r.total
        ),
    )
    .fix(FIX)
    .facts(
        r.groups
            .iter()
            .map(|g| format!("failure {}", g.failure.id)),
    )
    .details(r.groups.iter().map(|g| {
        format!(
            "{} ({} case(s); e.g. {})",
            g.failure.how, g.cases, g.example
        )
    }))
    .examples(examples(&r))
}

/// `diff` of the build the gate made, with the features of the contract.
fn featured(ctx: &Context) -> Check {
    let r = match report(ctx, "diff") {
        Ok(r) => r,
        Err(check) => return *check,
    };
    if r.failed == 0 && r.known == 0 && r.partial.is_none() {
        if let Some(check) = written_not_compared(r, "") {
            return check;
        }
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
    let first = r.groups.first().map_or("", |g| g.failure.how.as_str());
    Check::fail(
        "diff",
        format!(
            "{} of {} cases differ, in {ways} way(s): {first}",
            r.failed, r.total
        ),
    )
    .fix(never_ran_fix(&r.never_ran).unwrap_or_else(|| {
        format!(
            "replay with `{}`; the worst way to fail is first",
            ctx.replay(ctx.seed())
        )
    }))
    .facts(r.groups.iter().map(|g| format!("failure {}", g.failure.id)))
    .details(how)
    .examples(examples(r))
}

/// The case that stands for each way to fail, in the order of `groups`.
pub(super) fn examples(r: &DiffReport) -> impl Iterator<Item = Example> {
    r.groups.iter().map(|group| {
        let case = r
            .cases
            .iter()
            .find(|c| c.input == group.example && c.failure.as_ref() == Some(&group.failure));
        case.map_or_else(
            || Example {
                case: group.example.clone(),
                ..Example::default()
            },
            example,
        )
    })
}

/// As `diff` shows it: a shrunk input takes the place of the generated one.
fn example(c: &CaseResult) -> Example {
    let fuzz = c.fuzz.as_ref();
    let shrunk = fuzz.and_then(|f| f.shrunk.as_ref());
    Example {
        case: c.input.clone(),
        saved: fuzz.and_then(|f| f.saved.clone()),
        args: shrunk
            .and_then(|s| s.args.clone())
            .or_else(|| fuzz?.args.clone()),
        input: shrunk.and_then(|s| s.input.clone()),
        problems: shrunk.map_or(&c.problems, |s| &s.problems).clone(),
        first_diff: shrunk
            .map_or(c.first_diff.as_ref(), |s| s.first_diff.as_ref())
            .cloned(),
    }
}

/// A case that a person wrote and in which both programs hit the same limit: nothing holds the port
/// there, so it fails. A generated input can do that by chance, and is only listed.
pub(super) fn written_not_compared(r: &DiffReport, of: &str) -> Option<Check> {
    let cases: Vec<&CaseResult> = r
        .cases
        .iter()
        .filter(|c| c.limit.is_some() && c.fuzz.is_none())
        .collect();
    let limit = |c: &CaseResult| c.limit.clone().unwrap_or_default();
    let first = cases.first()?;
    let check = Check::fail(
        "diff",
        format!(
            "{of}{} written case(s) were not compared, both programs hit the same limit: {} ({})",
            cases.len(),
            first.input,
            limit(first)
        ),
    )
    .fix("give the case an input that ends, or raise `timeout` in riir.toml, in the commit that pins the cases")
    .facts(cases.iter().map(|c| format!("{of}not compared {}", c.input)))
    .details(cases.iter().map(|c| format!("{of}{} ({})", c.input, limit(c))));
    Some(check)
}

/// Every case where both programs hit a limit, the generated ones too: a pass must not be silent
/// about that.
pub(super) fn not_compared(r: &DiffReport, of: &str) -> Option<String> {
    r.limited_text().map(|text| format!("{of}{text}"))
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

/// No case compared anything because of the commands: what to say, and what to do.
fn nothing_ran(r: &DiffReport) -> Option<(String, String)> {
    if let Some(fix) = never_ran_fix(&r.never_ran) {
        let names: Vec<String> = r
            .never_ran
            .iter()
            .map(|n| format!("`{}`", n.program))
            .collect();
        let names = names.join(" and ");
        return Some((
            format!("{names} could not run in any case: nothing was compared"),
            fix,
        ));
    }
    // One command in some cases and the other in the rest.
    (r.matched + r.accepted == 0 && r.only_setup_failures()).then(|| {
        (
            "a command could not run in any of the cases: nothing was compared".to_string(),
            "check `old` and `new` in riir.toml: `diff` says for each case what stopped it"
                .to_string(),
        )
    })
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
    if let Some((problem, fix)) = nothing_ran(r) {
        return Check::fail("compared", problem.clone())
            .fix(fix)
            .facts([problem]);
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
