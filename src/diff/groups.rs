//! Failures put together by how they fail: 300 cases that differ are rarely 300 problems.
//!
//! Each failing case says how it fails, in words that leave out what is particular to its input (see
//! [`Signature`]). The id of a failure is a hash of those words, so it is the same after every run
//! and on every machine, and it outlives the edits of the port that have nothing to do with it.

use super::about::MORE_WAYS;
use super::accept::Hash;
use super::exec::{CaseRun, at};
use super::signature::Signature;
use super::{CaseResult, CaseSpec, DiffOptions, DiffReport, Written};
use crate::plan::cell;
use serde::Serialize;
use std::collections::HashMap;
use std::fmt::Write as _;

/// Characters of an id. A port fails in tens of ways, not in thousands.
const ID: usize = 8;

/// How a case fails.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Failure {
    /// Identifies `how`.
    pub id: String,
    /// `stdout: a number`, or `old: exit 0, new: exit 101 (panic in src/main.rs: not implemented)`.
    pub how: String,
    /// The port did it. Not when a command can't run or nothing is compared: then the run is wrong,
    /// and no list of known failures can have it.
    #[serde(skip)]
    pub(super) of_the_port: bool,
    /// A command could not start (or its preparation failed): the case compared nothing, so
    /// neither the time nor a "wrong" can be said of it.
    #[serde(skip)]
    pub(super) could_not_run: bool,
}

/// The cases that fail in the same way: most likely, one problem.
#[derive(Debug, Clone, Serialize)]
pub struct FailureGroup {
    #[serde(flatten)]
    pub failure: Failure,
    pub cases: usize,
    /// The one with the shortest input.
    pub example: String,
}

impl Failure {
    pub(super) fn new(how: &str) -> Self {
        let mut id = Hash::of(how);
        id.truncate(ID);
        Failure {
            id,
            how: how.to_string(),
            of_the_port: true,
            could_not_run: false,
        }
    }

    /// It says that the run is wrong, not the port.
    pub(super) fn of_the_run(how: &str) -> Self {
        Failure {
            of_the_port: false,
            ..Failure::new(how)
        }
    }

    /// As a list of known failures has it.
    pub(super) fn listed(id: &str, how: &str) -> Self {
        Failure {
            id: id.to_string(),
            how: how.to_string(),
            of_the_port: true,
            could_not_run: false,
        }
    }

    /// `None` when the case matches.
    pub(super) fn of(run: &CaseRun, files: &Written<'_>, opts: &DiffOptions) -> Option<Self> {
        if !run.changes.is_empty() {
            return Some(Failure::unstable(&run.changes));
        }
        let signature = Signature::of(run, files, opts)?;
        // A file that can't be read was not compared.
        let could_not_run = signature.is_setup_problem();
        let of_the_port = !could_not_run && !files.unreadable();
        let how = signature.lasting(run);
        // Two programs that both succeed are the usual thing: only the outputs are news.
        let how = how.strip_prefix("both: exit 0; ").unwrap_or(&how);
        Some(Failure {
            of_the_port,
            could_not_run,
            ..Failure::new(how)
        })
    }

    /// The answers change from one run to the next, so the first ones say little.
    fn unstable(problems: &[String]) -> Self {
        let changes = |who: &str| {
            let start = format!("{who} changes between runs");
            problems.iter().any(|p| p.starts_with(&start))
        };
        Failure::new(match (changes("old"), changes("new")) {
            (true, true) => "both programs change their answer between runs",
            (true, false) => "old changes its answer between runs",
            (false, true) => "new changes its answer between runs",
            (false, false) => "another result when it ran again",
        })
    }
}

/// How long the inputs of the cases are, by name.
pub(super) struct Sizes(HashMap<String, u64>);

impl Sizes {
    pub(super) fn of(opts: &DiffOptions, specs: &[CaseSpec]) -> Self {
        let size = |case: &CaseSpec| {
            let files = case.input.iter().chain(&case.stdin);
            let bytes = files
                .filter_map(|f| std::fs::metadata(at(opts.dir.as_deref(), f)).ok())
                .fold(0, |sum, m| m.len().saturating_add(sum));
            bytes.saturating_add(case.args.len() as u64)
        };
        Sizes(specs.iter().map(|c| (c.name.clone(), size(c))).collect())
    }

    /// A shrunk input counts for what is left of it. Not one that the clock cut short: another day
    /// it would have ended elsewhere.
    fn get(&self, case: &CaseResult) -> u64 {
        let shrunk = case.fuzz.as_ref().and_then(|f| f.shrunk.as_ref());
        match shrunk.filter(|s| s.stopped != Some("time")) {
            Some(s) => s.to_bytes as u64,
            None => self.0.get(&case.input).copied().unwrap_or(0),
        }
    }
}

/// Say how each failing case does, once everything is known about it: shrinking runs an input
/// again, and can find that the answer changes.
pub(super) fn name_failures(cases: &mut [CaseResult]) {
    for case in cases {
        if case.ok || case.accepted.is_some() || case.limited() {
            case.failure = None;
        } else if case.unstable {
            case.failure = Some(Failure::unstable(&case.problems));
        } else {
            case.failure
                .get_or_insert_with(|| Failure::new("another difference"));
        }
    }
}

/// Put the cases that `pick` chooses together by how they fail, the most common failure first.
pub(super) fn collect(
    cases: &[CaseResult],
    sizes: &Sizes,
    pick: impl Fn(&CaseResult) -> bool,
) -> Vec<FailureGroup> {
    let mut groups: Vec<(FailureGroup, (u8, u64))> = Vec::new();
    for case in cases.iter().filter(|c| pick(c)) {
        let Some(failure) = &case.failure else {
            continue;
        };
        // An input that was not saved can't be looked at.
        let size = (case.novelty(), sizes.get(case));
        match groups.iter_mut().find(|(g, _)| g.failure == *failure) {
            Some((group, shortest)) => {
                group.cases += 1;
                if size < *shortest {
                    *shortest = size;
                    group.example.clone_from(&case.input);
                }
            }
            None => groups.push((
                FailureGroup {
                    failure: failure.clone(),
                    cases: 1,
                    example: case.input.clone(),
                },
                size,
            )),
        }
    }
    let mut groups: Vec<FailureGroup> = groups.into_iter().map(|(group, _)| group).collect();
    // The sort is stable: the order of the contract decides between two that are as common.
    groups.sort_by_key(|g| std::cmp::Reverse(g.cases));
    groups
}

impl FailureGroup {
    /// `22 cases`
    pub fn count(&self) -> String {
        match self.cases {
            1 => "1 case".to_string(),
            n => format!("{n} cases"),
        }
    }
}

impl DiffReport {
    /// The cases that fail the run: first the shortest example of each group, then
    /// the rest, the ones that say something new before the others.
    pub fn failing(&self) -> Vec<&CaseResult> {
        let ranks: HashMap<&str, usize> = (self.groups.iter().map(|g| g.example.as_str()))
            .zip(0..)
            .collect();
        let rank = |c: &CaseResult| ranks.get(c.input.as_str()).copied();
        let mut failing: Vec<&CaseResult> = self.cases.iter().filter(|c| c.fails()).collect();
        failing.sort_by_key(|c| (rank(c).unwrap_or(usize::MAX), c.novelty()));
        failing
    }

    /// `, in 4 ways`, after the number of cases that differ. Nothing to say about a single one.
    pub fn ways(&self) -> String {
        match self.groups.len() {
            0 => String::new(),
            _ if self.failed < 2 => String::new(),
            1 => ", all in the same way".to_string(),
            n => format!(", in {n} ways"),
        }
    }

    /// What to say about how a case fails, and how many others do the same.
    pub(super) fn group_text(&self, case: &CaseResult) -> Option<String> {
        let failure = case.failure.as_ref()?;
        let group = self.groups.iter().find(|g| g.failure == *failure)?;
        let like = if group.example != case.input {
            format!("like {} · ", group.example)
        } else if group.cases > 1 {
            format!("{} like this · ", group.count())
        } else {
            String::new()
        };
        Some(format!("{like}{} · {}", failure.id, failure.how))
    }
}

/// The groups as a Markdown table. A single failing case needs none.
pub(super) fn table(r: &DiffReport) -> String {
    let mut md = String::new();
    if r.failed < 2 || r.groups.is_empty() {
        return md;
    }
    let _ = writeln!(
        md,
        "\n**{} cases differ{}**\n\n| Cases | How they fail | Shortest example | Id |\n|--:|---|---|---|",
        r.failed,
        r.ways()
    );
    for g in r.groups.iter().take(MORE_WAYS) {
        let _ = writeln!(
            md,
            "| {} | {} | {} | `{}` |",
            g.cases,
            cell(&g.failure.how),
            cell(&g.example),
            g.failure.id
        );
    }
    let rest = r.groups.len().saturating_sub(MORE_WAYS);
    if rest > 0 {
        let _ = writeln!(md, "\n…and {rest} more ways to fail");
    }
    md
}

/// The groups as text, one per line.
pub(super) fn lines(r: &DiffReport) -> Vec<String> {
    if r.failed < 2 || r.groups.is_empty() {
        return Vec::new();
    }
    std::iter::once(format!("{} cases differ{}", r.failed, r.ways()))
        .chain(r.groups.iter().map(|g| {
            let Failure { id, how, .. } = &g.failure;
            format!("{}, like {}: {id} · {how}", g.count(), g.example)
        }))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// They end up in people's files: another wording is another id.
    #[test]
    fn ids_do_not_change_with_the_version() {
        for (how, id) in [
            ("stdout: a number", "d79e2069"),
            ("new changes its answer between runs", "99c7d130"),
        ] {
            assert_eq!(Failure::new(how).id, id, "{how}");
        }
    }
}
