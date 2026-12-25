//! A recording of the original: run it once, commit what it answered, and compare the port with
//! that where the original can't run, or is gone.
//!
//! A recording can lie quietly. So it holds what the original printed, byte for byte, and the rules
//! of the contract apply when comparing; it only stands for the contract it was made with
//! (see `check`); and nothing but `--save-old` ever writes one (see `save`).

mod check;
mod drift;
mod files;
mod format;
mod save;
mod self_check;
#[cfg(test)]
mod tests;

pub(crate) use check::same_but_line_endings;
pub use drift::{Drift, DriftedCase, drift};
pub use save::{Saved, save_old};
pub use self_check::{SelfCheck, self_check};

use super::cases::clean;
use super::exec::{RunOutput, at};
use super::files::Files;
use super::input::Original;
use super::read_only::ReadOnly;
use super::time::Limits;
use super::{CaseSpec, DiffOptions};
use anyhow::{Context, Result, bail};
use files::Modes;
use format::{Contents, Recorded};
use serde::Serialize;
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::Path;

/// The recording that stands for the original, as reports show it.
#[derive(Debug, Clone, Serialize)]
pub struct OldRecorded {
    pub file: String,
    /// In UTC.
    pub date: String,
    /// Where the original ran: `linux x86_64`.
    pub platform: String,
    /// What can differ because the original ran somewhere else, and not because of the port.
    pub notes: Vec<String>,
}

impl OldRecorded {
    /// `recorded on 2026-12-22 16:20 UTC, linux x86_64`
    pub fn text(&self) -> String {
        format!("recorded on {}, {}", self.date, self.platform)
    }

    /// The same, for the reports that have a line for it.
    pub(super) fn line(&self) -> String {
        format!("{} ({}); it did not run now", self.text(), self.file)
    }
}

/// `linux x86_64`
fn platform() -> String {
    format!("{} {}", std::env::consts::OS, std::env::consts::ARCH)
}

/// A recording that was read and is whole. It may still not fit the contract: see [`check`].
pub(super) struct Recording {
    /// As the contract names it.
    shown: String,
    contents: Contents,
    /// Where each case is in `contents`.
    by_name: HashMap<String, usize>,
    modes: Modes,
}

/// The recording that `opts` asks for, if it asks for one.
pub(super) fn open(opts: &DiffOptions) -> Result<Option<Recording>> {
    let Some(path) = &opts.old_recorded else {
        return Ok(None);
    };
    let shown = shown(opts, path);
    if opts.fuzz > 0 {
        bail!(
            "--fuzz makes new inputs, and the recording {shown} doesn't say what the original answers \
             to them. Fuzz where the original runs, with --run-old, and move what it finds into the \
             corpus before you record again"
        );
    }
    let full = at(opts.dir.as_deref(), path);
    let bytes = match std::fs::read(&full) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => bail!(
            "there is no recording at {shown}. Make it where the original runs: \
             `cargo riir diff --save-old {shown}`"
        ),
        Err(e) => return Err(e).with_context(|| format!("cannot read {}", full.display())),
    };
    let contents = Contents::read(&String::from_utf8_lossy(&bytes))
        .map_err(|why| anyhow::anyhow!("the recording {shown} {why}"))?;
    let names = contents.cases.iter().map(|c| c.case.name.clone());
    Ok(Some(Recording {
        shown,
        by_name: names.enumerate().map(|(i, name)| (name, i)).collect(),
        contents,
        modes: Modes::of_this_machine()?,
    }))
}

/// The input of a case, to put it back after a run. One that can't be read is reported by the
/// program, or by `run_one`.
fn original(case: &CaseSpec, opts: &DiffOptions, read_only: &ReadOnly) -> Option<Original> {
    let input = case.input.as_ref().filter(|i| !read_only.holds(i))?;
    Original::read(input, at(opts.dir.as_deref(), input)).ok()
}

/// Run only the original on a case.
fn run_old(
    files: &Files<'_>,
    label: &str,
    case: &CaseSpec,
    index: usize,
    opts: &DiffOptions,
    original: Option<&Original>,
) -> RunOutput {
    let limit = Limits::new(case, opts).original();
    files.run(label, &opts.old, case, index, limit, original)
}

/// A path as reports show it: from where the commands run, when it is there.
fn shown(opts: &DiffOptions, path: &Path) -> String {
    let inside = opts.dir.as_deref().and_then(|d| path.strip_prefix(d).ok());
    inside.unwrap_or(path).display().to_string()
}

impl Recording {
    /// The options to compare with it: the contract may not have the command of an original that is
    /// gone, and nobody timed it here.
    pub(super) fn options<'a>(&self, opts: &'a DiffOptions) -> Cow<'a, DiffOptions> {
        if !opts.old.is_empty() && opts.timeout_factor.is_none() {
            return Cow::Borrowed(opts);
        }
        let mut own = opts.clone();
        own.timeout_factor = None;
        if own.old.is_empty() {
            own.old.clone_from(&self.contents.header.old);
        }
        Cow::Owned(own)
    }

    /// What the original answered to a case, as if it had just run.
    pub(super) fn play(&self, case: &CaseSpec, original: Option<&Original>) -> RunOutput {
        let at = self.by_name.get(&clean(&case.name));
        let Some(recorded) = at.and_then(|i| self.contents.cases.get(*i)) else {
            return RunOutput::failed(format!("{} has no such case", self.shown));
        };
        self.answer(recorded, case, original)
            .unwrap_or_else(|e| RunOutput::failed(format!("{e:#}")))
    }

    fn answer(
        &self,
        recorded: &Recorded,
        case: &CaseSpec,
        original: Option<&Original>,
    ) -> Result<RunOutput> {
        let mut ran = RunOutput {
            stdout: recorded.stdout.clone(),
            stderr: recorded.stderr.clone(),
            code: recorded.case.exit,
            signal: recorded.case.signal,
            spawn_error: None,
            stepped: !case.steps.is_empty(),
            ..RunOutput::failed(String::new())
        };
        if let Some(original) = original {
            // The input as it is, which is what a program that doesn't edit it leaves.
            original.check(&mut ran.files);
        }
        let input = case.input.as_deref();
        files::play(&recorded.files, self.modes, input, &mut ran.files)?;
        Ok(ran)
    }

    /// For the report of a run that `opts` describes, before [`Recording::options`].
    pub(super) fn report(&self, opts: &DiffOptions) -> OldRecorded {
        let header = &self.contents.header;
        let mut notes = Vec::new();
        let here = platform();
        if header.platform != here {
            notes.push(format!(
                "The original ran on {}, and this is {here}. Line endings, path separators, \
                 permissions, exit codes of crashes and the last digits of decimals can differ because \
                 of that. Before you blame the port, record on this platform too.",
                header.platform
            ));
        }
        if !header.clean_env {
            notes.push(
                "The original ran with the time zone, the language and the width of the machine that \
                 recorded it, and the port runs with the ones of this one. `clean_env = true` in \
                 riir.toml gives both the same, once you record again."
                    .to_string(),
            );
        }
        if opts.timeout_factor.is_some() {
            notes.push(
                "`timeout_factor` was not applied, because the original did not run here: the port \
                 gets the whole `timeout`."
                    .to_string(),
            );
        }
        OldRecorded {
            file: self.shown.clone(),
            date: header.date.clone(),
            platform: header.platform.clone(),
            notes,
        }
    }
}
