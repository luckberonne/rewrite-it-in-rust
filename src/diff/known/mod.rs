//! Cases that fail for now: what lets `diff` gate a port from its first day.
//!
//! The list says which cases fail and how (see [`Failure`]). A listed case that fails as listed does
//! not fail the run. Anything else does: another case, or the same one in another way. Entries come
//! off as the port gets better, and only go on when somebody asks for it.
//!
//! This is not `[[diff.accept]]`, which keeps a difference for good and says why. The reports never
//! put the two together, and none calls it parity while a known failure is left.

mod file;
mod text;

use file::Entry;
pub use file::KnownList;
pub use text::verdict;
pub(super) use text::{about, junit_reason, lines};

use super::accept::Hash;
use super::cases::clean;
use super::groups::{self, Failure, FailureGroup, Sizes};
use super::{CaseResult, CaseSpec, DiffOptions, DiffReport, Partial};
use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

/// Generated inputs are listed by what they are. Their number means something else as soon as the
/// seed or the corpus changes.
const GENERATED: &str = "fuzz:";

/// The list a run starts from.
#[derive(Debug, Clone, Default)]
pub struct Known {
    /// Where it is, or where it goes.
    pub file: Option<PathBuf>,
    /// `None`: there is no list.
    pub list: Option<KnownList>,
    pub update: Option<Update>,
    /// The run has other inputs than the contract. Nothing is known about the cases it lacks.
    pub other_inputs: bool,
}

/// What `--update-known` may do to the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Update {
    Shrink,
    /// Also take in the failures of this run.
    Grow,
}

/// How a failing case is on the list.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum KnownAs {
    Failing,
    /// It fails at times: nobody looks at how.
    Intermittent,
}

/// The list against what happened.
#[derive(Debug, Clone, Default, Serialize)]
pub struct KnownFailures {
    pub file: String,
    /// Entries of the list, after the update if there was one.
    pub listed: usize,
    /// Cases that fail as listed, by how they fail.
    pub failing: usize,
    pub groups: Vec<FailureGroup>,
    /// Cases that nobody watches.
    pub intermittent: Vec<Intermittent>,
    /// Entries to take out: nothing fails like they say.
    pub outdated: Vec<Outdated>,
    /// Listed cases that fail in another way, which counts as a new failure.
    pub changed: Vec<Changed>,
    /// Entries of cases that did not run.
    pub not_run: usize,
    /// What the update did.
    pub added: usize,
    pub removed: usize,
    /// Failures that no list can have: they say that the run is wrong, not the port.
    pub refused: usize,
    /// The list to write.
    #[serde(skip)]
    updated: Option<KnownList>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Intermittent {
    pub case: String,
    /// It failed this time.
    pub failed: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct Outdated {
    pub case: String,
    pub why: &'static str,
}

#[derive(Debug, Clone, Serialize)]
pub struct Changed {
    pub case: String,
    /// How the list says that it fails.
    pub listed: Failure,
}

impl Known {
    /// The case does not fail the run: it is on the list, or is about to be.
    pub(super) fn lets_pass(&self, case: &CaseResult) -> bool {
        let of_the_port = case.failure.as_ref().is_some_and(|f| f.of_the_port);
        case.known.is_some() || self.update == Some(Update::Grow) && of_the_port
    }

    /// How the list has a failure of the case with this key, if it does.
    pub(super) fn covers(&self, key: &str, failure: &Failure) -> Option<KnownAs> {
        covers(self.list.as_ref()?, key, failure)
    }
}

fn covers(list: &KnownList, key: &str, failure: &Failure) -> Option<KnownAs> {
    if !failure.of_the_port {
        None
    } else if list.has(key, &Entry::Intermittent) {
        Some(KnownAs::Intermittent)
    } else {
        list.has(key, &Entry::Fails(failure.id.clone()))
            .then_some(KnownAs::Failing)
    }
}

/// What a case is called on the list.
pub(super) fn key(case: &CaseResult) -> String {
    match &case.fuzz {
        Some(fuzz) => fuzz.input_id.clone(),
        None => clean(&case.input),
    }
}

/// Identifies a generated input, with the arguments and the environment it runs with.
pub(super) fn input_id(case: &CaseSpec, data: &[u8]) -> String {
    let mut hash = Hash::new();
    hash.add(Some(case.args.as_bytes()));
    for (name, value) in &case.env {
        hash.add(Some(name.as_bytes()));
        hash.add(Some(value.as_bytes()));
    }
    // Only when there are some: the other names on a list stay what they were.
    for name in &case.unset {
        hash.add(Some(b"unset"));
        hash.add(Some(name.as_bytes()));
    }
    // With an input, that is what was mutated, and stdin is a file of the contract.
    let stdin = case.stdin.as_ref().map(|p| clean(&p.to_string_lossy()));
    match &case.input {
        Some(_) => hash.add(stdin.as_deref().map(str::as_bytes)),
        None => hash.add(Some(b"stdin")),
    }
    hash.add(Some(data));
    format!("{GENERATED}{}", hash.text())
}

/// What became of one entry.
enum State {
    /// The case fails like this.
    Holds,
    /// The case fails, and not like this.
    Changed,
    Intermittent(bool),
    Outdated(&'static str),
    NotRun,
}

/// The cases of a run by their names on the list.
struct Ran<'a> {
    cases: HashMap<String, &'a CaseResult>,
    left_out: HashSet<String>,
    /// Every match may be two programs that fail for a reason that has nothing to do with the port.
    nothing_compared: bool,
    other_inputs: bool,
}

impl Ran<'_> {
    fn state(&self, list: &KnownList, key: &str, entry: &Entry) -> State {
        let Some(case) = self.cases.get(key) else {
            let unknown = key.starts_with(GENERATED) || self.other_inputs;
            return if unknown || self.left_out.contains(key) {
                State::NotRun
            } else {
                State::Outdated("no case has this name")
            };
        };
        if case.accepted.is_some() {
            return State::Outdated("accepted in riir.toml");
        }
        match entry {
            Entry::Intermittent => State::Intermittent(!case.ok),
            Entry::Fails(_) if case.ok && self.nothing_compared => State::NotRun,
            Entry::Fails(_) if case.ok => State::Outdated("it matches now"),
            Entry::Fails(id) if case.failure.as_ref().is_some_and(|f| f.id == *id) => State::Holds,
            Entry::Fails(_) => {
                let covered = case.failure.as_ref().and_then(|f| covers(list, key, f));
                match covered {
                    Some(_) => {
                        State::Outdated("listed twice, and it fails like the other entry says")
                    }
                    None => State::Changed,
                }
            }
        }
    }
}

/// Hold the list against the cases, update it if asked to, and mark the cases it covers.
pub(super) fn settle(
    opts: &DiffOptions,
    cases: &mut [CaseResult],
    partial: Option<&Partial>,
    nothing_compared: bool,
    sizes: &Sizes,
) -> Option<KnownFailures> {
    let known = &opts.known;
    let grow = known.update == Some(Update::Grow);
    let before = match &known.list {
        Some(list) => list.clone(),
        None if grow => KnownList::default(),
        None => return None,
    };
    let mut summary = KnownFailures {
        file: known.file.as_deref().map(shown_path).unwrap_or_default(),
        ..KnownFailures::default()
    };
    let mut list = before.clone();
    let ran = Ran {
        cases: cases.iter().map(|c| (key(c), c)).collect(),
        left_out: partial
            .iter()
            .flat_map(|p| p.names.iter().map(|n| clean(n)))
            .collect(),
        nothing_compared,
        other_inputs: known.other_inputs,
    };
    for (case, entry) in before.entries() {
        match ran.state(&before, &case, &entry) {
            State::Holds => {}
            State::NotRun => summary.not_run += 1,
            State::Intermittent(failed) => {
                summary.intermittent.push(Intermittent { case, failed });
            }
            State::Outdated(_) if known.update.is_some() => {
                list.remove(&case, &entry);
                summary.removed += 1;
            }
            State::Outdated(why) => summary.outdated.push(Outdated { case, why }),
            State::Changed => {
                if let (Entry::Fails(id), false) = (&entry, grow) {
                    let listed = Failure::listed(id, before.how(id));
                    summary.changed.push(Changed { case, listed });
                }
            }
        }
    }
    drop(ran);
    if grow {
        for case in cases.iter_mut().filter(|c| c.fails()) {
            let key = key(case);
            let Some(failure) = case.failure.as_ref().filter(|f| f.of_the_port) else {
                summary.refused += 1;
                continue;
            };
            list.forget(&key);
            if case.unstable {
                list.add_intermittent(&key);
                case.known = Some(KnownAs::Intermittent);
                summary.intermittent.push(Intermittent {
                    case: key,
                    failed: true,
                });
            } else {
                list.add_failing(&key, failure);
                case.known = Some(KnownAs::Failing);
            }
            summary.added += 1;
        }
    }
    summary.listed = list.len();
    summary.groups = groups::collect(cases, sizes, |c| c.known == Some(KnownAs::Failing));
    summary.failing = summary.groups.iter().map(|g| g.cases).sum();
    summary.updated = (list != before).then_some(list);
    Some(summary)
}

/// The path as the user would write it.
fn shown_path(path: &Path) -> String {
    let here = std::env::current_dir().ok();
    let short = here.and_then(|h| path.strip_prefix(h).ok());
    short.unwrap_or(path).display().to_string()
}

/// Write the list that `--update-known` left. Returns what to tell the user.
pub fn save_known(opts: &DiffOptions, report: &DiffReport) -> Result<Option<String>> {
    let (Some(_), Some(path), Some(known)) =
        (opts.known.update, &opts.known.file, &report.known_failures)
    else {
        return Ok(None);
    };
    let Some(list) = &known.updated else {
        return Ok(Some(format!("{}: nothing to update", known.file)));
    };
    // In one step: an interrupted write must not lose the list.
    let part = path.with_extension("toml.part");
    std::fs::write(&part, list.render())
        .and_then(|()| std::fs::rename(&part, path))
        .with_context(|| format!("cannot write {}", path.display()))?;
    Ok(Some(format!(
        "{}: {} added, {} removed, {} left",
        known.file, known.added, known.removed, known.listed
    )))
}
