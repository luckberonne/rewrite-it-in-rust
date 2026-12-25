//! `cargo riir status --check-old`: whether the original still answers what the recording says.
//!
//! A program that is being replaced still gets fixes. The recording doesn't know, and a port that
//! matches it would match an original that is no longer there.

use super::check::source_changes;
use super::{OldRecorded, Recording, open, original, run_old};
use crate::diff::cases::build_cases;
use crate::diff::exec::{CaseRun, RunOutput, broken, quoted_placeholder};
use crate::diff::files::Files;
use crate::diff::read_only::ReadOnly;
use crate::diff::{CaseSpec, DiffOptions, FirstDiff, compare};
use anyhow::{Result, bail};
use serde::Serialize;

/// What running the original again showed.
#[derive(Debug, Clone, Serialize)]
pub struct Drift {
    /// It was compared with this.
    pub old_recorded: OldRecorded,
    pub old: String,
    pub total: usize,
    /// The cases where the original answers something else now.
    pub drifted: Vec<DriftedCase>,
    /// What changed in the files of `old_sources`.
    pub sources: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DriftedCase {
    pub input: String,
    pub problems: Vec<String>,
    /// `old` is the recording, and `new` the original as it is now.
    pub first_diff: Option<FirstDiff>,
}

impl Drift {
    /// The recording says what the original does today, and was made with the files it has now.
    pub fn holds(&self) -> bool {
        self.drifted.is_empty() && self.sources.is_empty()
    }
}

/// Run the original on every case of the contract, and compare it with its recording under the
/// rules of the contract. The port does not run.
pub fn drift(opts: &DiffOptions) -> Result<Drift> {
    let opts = &DiffOptions {
        new: opts.old.clone(),
        ..opts.clone()
    };
    if opts.old.is_empty() {
        bail!(
            "the contract has no `old`, so there is no original to run: it needs the command to check \
             the recording"
        );
    }
    if let Some(it) = quoted_placeholder(&opts.old) {
        bail!("don't put quotes around {it}: the path is already passed safely quoted");
    }
    let Some(recording) = open(opts)? else {
        bail!(
            "the contract has no `old_recorded`, so there is nothing to compare the original with: \
             `cargo riir diff --save-old FILE` makes a recording"
        );
    };
    let specs = build_cases(opts)?;
    recording.check_cases(opts, &specs)?;
    let read_only = ReadOnly::before(opts, &specs);
    let files = Files::new(opts, &specs)?;
    let mut drifted = Vec::new();
    // Why the original did not run to the end, for each case where it didn't.
    let mut broken = Vec::new();
    for (index, case) in specs.iter().enumerate() {
        match look(&recording, &files, case, index, opts, &read_only) {
            Seen::Same => {}
            Seen::Drifted(case) => drifted.push(case),
            Seen::Broken(why) => {
                broken.push(why.clone());
                drifted.push(DriftedCase {
                    input: case.name.clone(),
                    problems: vec![why],
                    first_diff: None,
                });
            }
        }
    }
    read_only.check()?;
    // An original that isn't here did not change.
    if let Some(why) = broken.first().filter(|_| broken.len() == specs.len()) {
        bail!("nothing was checked, because the original does not run here: {why}");
    }
    Ok(Drift {
        old_recorded: recording.report(opts),
        old: opts.old.clone(),
        total: specs.len(),
        drifted,
        sources: source_changes(&recording.contents.sources, opts)?,
    })
}

enum Seen {
    Same,
    Drifted(DriftedCase),
    Broken(String),
}

/// Run the original on a case and compare it with its recording.
fn look(
    recording: &Recording,
    files: &Files<'_>,
    case: &CaseSpec,
    index: usize,
    opts: &DiffOptions,
    read_only: &ReadOnly,
) -> Seen {
    let original = original(case, opts, read_only);
    let ran = CaseRun {
        old: recording.play(case, original.as_ref()),
        new: run_old(files, "now", case, index, opts, original.as_ref()),
        times: Vec::new(),
        complete: true,
        changes: Vec::new(),
        masks: Vec::new(),
        steps: case.steps.clone(),
    };
    if let Some(why) = broken("the original", &ran.new) {
        return Seen::Broken(why);
    }
    let opts = &*opts.for_case(&case.name);
    let (mut problems, first_diff) = compare::problems(&ran, &files.judge(&ran, opts), opts);
    if same_crash(&ran.old, &ran.new) {
        // It crashed when it was recorded too, and the contract accepts that.
        problems.retain(|p| p != compare::BOTH_CRASHED);
    }
    if problems.is_empty() {
        return Seen::Same;
    }
    Seen::Drifted(DriftedCase {
        input: case.name.clone(),
        problems,
        first_diff,
    })
}

fn same_crash(a: &RunOutput, b: &RunOutput) -> bool {
    a.signal.is_some() && a.signal == b.signal
}
