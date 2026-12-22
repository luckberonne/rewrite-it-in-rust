//! What the reports say about known failures. All of them use the same words.

use super::{KnownAs, KnownFailures};
use crate::diff::about::MORE_WAYS;
use crate::diff::groups::Failure;
use crate::diff::{CaseResult, DiffReport};

fn cases(n: usize) -> String {
    match n {
        1 => "1 case".to_string(),
        n => format!("{n} cases"),
    }
}

/// `in 4 ways`
fn ways(n: usize) -> String {
    match n {
        1 => "in 1 way".to_string(),
        n => format!("in {n} ways"),
    }
}

/// Up to five names, and how many more there are.
fn some_of(names: impl ExactSizeIterator<Item = String>) -> String {
    const SHOWN: usize = 5;
    let more = names.len().saturating_sub(SHOWN);
    let mut text = names.take(SHOWN).collect::<Vec<_>>().join(", ");
    if more > 0 {
        text.push_str(&format!(" and {more} more"));
    }
    text
}

impl KnownFailures {
    /// What is left of the list: `35 known ones remain, in 4 ways`.
    fn remaining(&self) -> String {
        let mut parts = Vec::new();
        if self.failing > 0 {
            parts.push(format!(
                "{} known ones remain, {}",
                self.failing,
                ways(self.groups.len())
            ));
        }
        if !self.intermittent.is_empty() {
            parts.push(format!(
                "{} fail only at times, and nobody watches them",
                cases(self.intermittent.len())
            ));
        }
        if self.not_run > 0 {
            parts.push(format!("{} of the list did not run", self.not_run));
        }
        parts.join("; ")
    }
}

/// The last word on a run that has a list: never parity while something is on it. `None` when the
/// list is empty or there is none.
pub fn verdict(r: &DiffReport) -> Option<String> {
    let known = r.known_failures.as_ref()?;
    if r.failed > 0 {
        let mut text = format!(
            "{} not on the list of {}: fix what broke.",
            cases(r.failed),
            known.file
        );
        if let Some(changed) = known.changed.first() {
            text.push_str(&format!(
                " {} on it, and fail in another way now. If that is progress, look at each and list it again: \
                 cargo riir diff --case '{}' --update-known --allow-new",
                match known.changed.len() {
                    1 => "1 was".to_string(),
                    n => format!("{n} were"),
                },
                changed.case
            ));
        }
        return Some(text);
    }
    if known.listed == 0 {
        return None;
    }
    if !known.outdated.is_empty() {
        return Some(format!(
            "No new failures, and {} no longer fail as {} says. Keep it that way: take them out with \
             `cargo riir diff --update-known`.",
            cases(known.outdated.len()),
            known.file
        ));
    }
    let ran = match &r.partial {
        Some(p) => format!(" in the cases that ran, but only {}", p.text()),
        None => String::new(),
    };
    Some(format!(
        "No new failures{ran}. Not parity yet: {}.",
        known.remaining()
    ))
}

/// What the list says about this run, one line each.
pub(in crate::diff) fn lines(r: &DiffReport) -> Vec<String> {
    let Some(known) = &r.known_failures else {
        return Vec::new();
    };
    let mut lines = Vec::new();
    if known.failing > 0 {
        lines.push(format!(
            "{} fail as {} says, {}:",
            cases(known.failing),
            known.file,
            ways(known.groups.len())
        ));
        for g in known.groups.iter().take(MORE_WAYS) {
            let Failure { id, how, .. } = &g.failure;
            lines.push(format!("  {}, like {}: {id} · {how}", g.count(), g.example));
        }
        let more = known.groups.len().saturating_sub(MORE_WAYS);
        if more > 0 {
            lines.push(format!("  and {more} more ways (--json lists them)"));
        }
    }
    if !known.intermittent.is_empty() {
        let names = known.intermittent.iter().map(|i| {
            let now = if i.failed { "failed" } else { "did not fail" };
            format!("{} ({now} this time)", i.case)
        });
        lines.push(format!(
            "intermittent, nobody watches them: {}",
            some_of(names)
        ));
    }
    if !known.outdated.is_empty() {
        let names = known
            .outdated
            .iter()
            .map(|o| format!("{} ({})", o.case, o.why));
        lines.push(format!("to take off the list: {}", some_of(names)));
    }
    if known.not_run > 0 {
        lines.push(format!("{} of the list did not run", known.not_run));
    }
    if known.refused > 0 {
        lines.push(format!(
            "{} not listed: a command can't run or nothing is compared, and that is not the port",
            cases(known.refused)
        ));
    }
    if known.failing > 0 && r.matched == 0 {
        lines.push(
            "not one case matches: check that both commands run the right programs before you trust the list"
                .to_string(),
        );
    }
    lines
}

/// What the list has to do with a new failure.
pub(in crate::diff) fn about(r: &DiffReport, case: &CaseResult) -> Option<String> {
    let known = r.known_failures.as_ref()?;
    let failure = case.failure.as_ref().filter(|_| case.fails())?;
    let key = super::key(case);
    if let Some(before) = known.changed.iter().find(|c| c.case == key) {
        let Failure { id, how, .. } = &before.listed;
        return Some(format!("known to fail in another way: {id} · {how}"));
    }
    let group = known.groups.iter().find(|g| g.failure == *failure)?;
    Some(format!(
        "fails like {} on the list, and is not on it",
        cases(group.cases)
    ))
}

/// Why JUnit shows a failing case as skipped.
pub(in crate::diff) fn junit_reason(r: &DiffReport, case: &CaseResult) -> Option<String> {
    let file = &r.known_failures.as_ref()?.file;
    let how = &case.failure.as_ref()?.how;
    Some(match case.known? {
        KnownAs::Failing => format!("known failure, in {file}: {how}"),
        KnownAs::Intermittent => format!("intermittent, in {file}: {how}"),
    })
}
