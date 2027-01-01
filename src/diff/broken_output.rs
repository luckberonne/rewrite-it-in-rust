//! `broken_output` of `[diff]` and `--broken-output`: what the programs do when their output goes
//! nowhere. A program in Rust gets an error where one in C is ended by a signal, so `tool | head` can
//! show a panic, and one that drops the errors of its last write says that all went well on a full
//! disk. One case is enough: the one that prints the most.
//!
//! The port is not asked to fail with the same words or the same code, only not to do worse: to stay
//! quiet where the original does, and to fail where the original does.

use super::accept::Hash;
use super::cases::accept_for;
use super::exec::{CaseRun, RunOutput, exit_name, run_case};
use super::files::Files;
use super::groups::Failure;
use super::panics;
use super::{CaseResult, CaseSpec, DiffOptions, starts_container};
use anyhow::Result;
use serde::{Deserialize, Serialize};
use std::process::Stdio;

/// Where the output of a program goes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Broken {
    /// To a pipe that nobody reads, as after `| head` has what it wants.
    Closed,
    /// To a disk with no space left (`/dev/full`, only on Linux).
    Full,
}

impl Broken {
    pub const ALL: [Broken; 2] = [Broken::Closed, Broken::Full];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Broken::Closed => "closed",
            Broken::Full => "full",
        }
    }

    pub(super) fn case(self) -> String {
        format!("{NAME}{}", self.name())
    }

    fn text(self) -> &'static str {
        match self {
            Broken::Closed => "nobody reads the output (`| head`)",
            Broken::Full => "the disk is full (`> /dev/full`)",
        }
    }

    /// Why it can't be tried on this system.
    fn missing(self) -> Option<&'static str> {
        if cfg!(windows) {
            Some("not on Windows")
        } else if self == Broken::Full && !std::path::Path::new("/dev/full").exists() {
            Some("this system has no /dev/full")
        } else {
            None
        }
    }

    pub(super) fn stdout(self) -> std::io::Result<Stdio> {
        match self {
            Broken::Closed => {
                let (reader, writer) = std::io::pipe()?;
                // Before the program starts: its first write fails, on every machine.
                drop(reader);
                Ok(writer.into())
            }
            Broken::Full => Ok(std::fs::OpenOptions::new()
                .write(true)
                .open("/dev/full")?
                .into()),
        }
    }
}

/// What was tried, for the report. The differences are cases like any other.
#[derive(Debug, Clone, Serialize)]
pub struct BrokenOutput {
    /// The case that ran, if any prints something.
    pub case: Option<String>,
    pub tried: Vec<Broken>,
    /// What was not tried, and why.
    pub skipped: Vec<String>,
    /// Of those tried, the ones where the port does worse.
    pub failed: Vec<Broken>,
}

impl BrokenOutput {
    /// Part of the cases ran: the one to try may not be among them.
    pub(super) fn left_out() -> Self {
        BrokenOutput {
            case: None,
            tried: Vec::new(),
            skipped: vec!["not every case ran".to_string()],
            failed: Vec::new(),
        }
    }

    /// The line of the report, if it has something to say, and whether nothing was tried. What the
    /// port does worse is in its cases.
    pub fn line(&self) -> Option<(String, bool)> {
        let mut parts = Vec::new();
        let good: Vec<&str> = self
            .tried
            .iter()
            .filter(|b| !self.failed.contains(b))
            .map(|b| b.text())
            .collect();
        if let Some(case) = self.case.as_ref().filter(|_| !good.is_empty()) {
            parts.push(format!(
                "no worse than the original when {}, on case {case}",
                good.join(", or when ")
            ));
        }
        if !self.skipped.is_empty() {
            parts.push(format!("not tried: {}", self.skipped.join("; ")));
        }
        (!parts.is_empty()).then(|| {
            let line = format!("broken output: {}", parts.join("; "));
            (line, self.tried.is_empty())
        })
    }
}

/// How a program ends when its output arrives.
struct Usual {
    code: Option<i32>,
    lines: usize,
    panics: bool,
}

fn said(r: &RunOutput) -> usize {
    let text = String::from_utf8_lossy(&r.stderr);
    text.lines().filter(|l| !l.trim().is_empty()).count()
}

fn panicked(r: &RunOutput) -> bool {
    panics::place(&String::from_utf8_lossy(&r.stderr)).is_some()
}

impl Usual {
    fn of(r: &RunOutput) -> Self {
        Usual {
            code: r.code,
            lines: said(r),
            panics: panicked(r),
        }
    }

    /// It ended as always or by SIGPIPE, and said nothing more.
    fn quiet(&self, r: &RunOutput) -> bool {
        // 141: a shell between the program and us saw the signal.
        let ended = r.signal == Some(13) || r.code == Some(141) || r.code == self.code;
        ended && r.timed_out.is_none() && said(r) <= self.lines
    }
}

/// The case to try: the one that prints the most of those that match.
#[derive(Default)]
pub(super) struct Candidate {
    found: Option<(usize, usize, Usual, Usual)>,
}

impl Candidate {
    /// `index` is that of a case of the corpus that matches.
    pub(super) fn saw(&mut self, index: usize, case: &CaseSpec, ran: &CaseRun) {
        let bytes = ran.old.stdout.len();
        let most = self.found.as_ref().map_or(0, |f| f.1);
        if case.steps.is_empty() && bytes > most {
            let (old, new) = (Usual::of(&ran.old), Usual::of(&ran.new));
            self.found = Some((index, bytes, old, new));
        }
    }

    pub(super) fn run(
        self,
        opts: &DiffOptions,
        specs: &[CaseSpec],
    ) -> Result<(BrokenOutput, Vec<CaseResult>)> {
        let mut out = BrokenOutput {
            case: None,
            tried: Vec::new(),
            skipped: Vec::new(),
            failed: Vec::new(),
        };
        let mut failing = Vec::new();
        let why = if opts.old_recorded.is_some() {
            Some("the original is a recording (--run-old runs it)")
        } else if starts_container(&opts.old) || starts_container(&opts.new) {
            Some("a command starts a container, and it is the one that writes")
        } else if [&opts.old, &opts.new]
            .iter()
            .any(|c| crate::http::is_command(c))
        {
            Some("a command goes through `cargo riir http`, and it is the one that writes")
        } else if self.found.is_none() {
            Some("no case that matches prints anything (cases with steps are left out)")
        } else {
            None
        };
        let Some((index, _, old, new)) = self.found.filter(|_| why.is_none()) else {
            out.skipped.extend(why.map(String::from));
            return Ok((out, failing));
        };
        let case = &specs[index];
        out.case = Some(case.name.clone());
        for &how in &opts.broken_output {
            if let Some(why) = how.missing() {
                out.skipped.push(format!("{}: {why}", how.name()));
                continue;
            }
            let own = DiffOptions {
                stdout: Some(how),
                ..opts.for_case(&case.name).into_owned()
            };
            let files = Files::new(&own, specs)?;
            // Twice when it does worse: a machine under load can end a program in another way.
            let judge = || {
                let ran = run_case(case, index, 1, &own, &files, None);
                let worse = worse(how, (&old, &ran.old), (&new, &ran.new));
                worse.map(|(what, problem)| (what, problem, ran))
            };
            if let Some(e) = judge().and_then(|_| judge()) {
                out.failed.push(how);
                failing.push(result(opts, how, case, e));
            }
            out.tried.push(how);
        }
        Ok((out, failing))
    }
}

const PANICS: &str = "new panics";
const HANGS: &str = "new does not end";

/// What the port does worse, in a few words that stay the same and in full.
fn worse(
    how: Broken,
    (old_usual, old): (&Usual, &RunOutput),
    (new_usual, new): (&Usual, &RunOutput),
) -> Option<(&'static str, String)> {
    let ends = |r: &RunOutput| {
        let first = super::quiet::last_error(r);
        let first = first.map_or(String::new(), |l| format!(", saying: {l}"));
        match r.timed_out {
            Some(limit) => format!("is still running after {limit}"),
            None => match exit_name(r).as_str() {
                "signal 13" => format!("ends by SIGPIPE{first}"),
                n if r.signal.is_some() => format!("ends by {n}{first}"),
                n => format!("ends with exit {n}{first}"),
            },
        }
    };
    let what = if panicked(new) && !new_usual.panics {
        PANICS
    } else if new.timed_out.is_some() && old.timed_out.is_none() {
        HANGS
    } else if how == Broken::Closed && old_usual.quiet(old) && !new_usual.quiet(new) {
        "old ends quietly and new does not"
    } else if how == Broken::Full && old.code != Some(0) && new.code == Some(0) {
        "old fails and new says that all went well"
    } else {
        return None;
    };
    Some((
        what,
        format!(
            "when {}, {what}: old {}; new {}",
            how.text(),
            ends(old),
            ends(new)
        ),
    ))
}

/// What starts the name of the cases of this trial, as an accept entry has it.
pub(crate) const NAME: &str = "[broken output] ";

fn result(
    opts: &DiffOptions,
    how: Broken,
    case: &CaseSpec,
    (what, problem, ran): (&str, String, CaseRun),
) -> CaseResult {
    let name = how.case();
    let text = format!("output {}: {what}", how.name());
    // As in any case: no reason covers a port that does not run to the end.
    let difference = (what != PANICS && what != HANGS).then(|| Hash::of(&text));
    let covering = accept_for(opts, &name).filter(|e| {
        let pinned = e.difference.as_ref();
        difference.is_some() && (pinned.is_none() || pinned == difference.as_ref())
    });
    CaseResult {
        failure: covering.is_none().then(|| Failure::new(&text)),
        accepted: covering.map(|e| e.reason.clone()),
        pinned: covering.is_some_and(|e| e.difference.is_some()),
        difference,
        old_ms: ran.old.elapsed.as_secs_f64() * 1000.0,
        new_ms: ran.new.elapsed.as_secs_f64() * 1000.0,
        ..CaseResult::failing(
            name,
            vec![format!("{problem}. Tried on case {}", case.name)],
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ran(code: Option<i32>, signal: Option<i32>, stderr: &str) -> RunOutput {
        RunOutput {
            stderr: stderr.into(),
            code,
            signal,
            spawn_error: None,
            ..RunOutput::failed(String::new())
        }
    }

    fn found(how: Broken, old: &RunOutput, new: &RunOutput) -> Option<&'static str> {
        let usual = Usual::of(&ran(Some(0), None, ""));
        worse(how, (&usual, old), (&usual, new)).map(|w| w.0)
    }

    #[test]
    fn only_what_the_port_does_worse_is_a_difference() {
        let quiet = ran(None, Some(13), "");
        let fine = ran(Some(0), None, "");
        let complains = ran(Some(1), None, "x: Broken pipe\n");
        let panics = ran(
            Some(101),
            None,
            "thread 'main' panicked at src/main.rs:1:2:\nx\n",
        );
        use Broken::{Closed, Full};
        assert_eq!(found(Closed, &quiet, &fine), None);
        assert_eq!(found(Closed, &complains, &quiet), None);
        assert_eq!(found(Closed, &complains, &complains), None);
        assert_eq!(
            found(Closed, &quiet, &complains),
            Some("old ends quietly and new does not")
        );
        assert_eq!(found(Closed, &complains, &panics), Some("new panics"));
        assert_eq!(found(Full, &complains, &complains), None);
        assert_eq!(found(Full, &fine, &complains), None);
        assert_eq!(
            found(Full, &complains, &fine),
            Some("old fails and new says that all went well")
        );
    }
}
