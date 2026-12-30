//! A program that could not run in any case: nothing was compared, so the generated inputs have
//! nothing to teach, and what there is to do is to fix the command.

use super::DiffOptions;
use super::exec::{CaseRun, broken};
use super::quiet::last_error;
use super::signature::Ending;
use serde::Serialize;

/// A program that did not run in one single case of a run.
#[derive(Debug, Clone, Serialize)]
pub struct NeverRan {
    /// `old` or `new`.
    pub program: &'static str,
    pub command: String,
    /// What stopped it in the first case, with what the system said.
    pub why: String,
    /// The command itself could not start, and not `before` or the input of the case.
    #[serde(skip)]
    of_the_command: bool,
    /// Cases were left out of the run, so this is not said of all of them.
    #[serde(skip)]
    partial: bool,
}

impl NeverRan {
    /// Which cases it did not run in.
    fn of(&self) -> &'static str {
        if self.partial {
            "any case that ran"
        } else {
            "any case"
        }
    }

    /// What happened and what to look at.
    fn text(&self) -> String {
        let NeverRan {
            program,
            command,
            why,
            ..
        } = self;
        let of = self.of();
        if !self.of_the_command {
            return format!("`{program}` could not run in {of}: {why}. Fix that first.");
        }
        let what = if *program == "new" {
            "that the port is built, that the path is right, that what runs it is installed"
        } else {
            "that the program and what runs it are installed, that the path is right"
        };
        format!(
            "`{program}` could not run in {of}: `{command}`: {why}. Check `{program}` in riir.toml or --{program}: {what}, and that the file can be executed."
        )
    }

    /// The same as what to do in the gate, which reads the commands from the contract.
    fn fix(&self) -> String {
        let NeverRan {
            program,
            command,
            why,
            ..
        } = self;
        if !self.of_the_command {
            format!("`{program}` could not run in any case, fix this first: {why}")
        } else if *program == "new" {
            "the port's command does not start in any case: check `new` in riir.toml points at a binary that exists (a `CARGO_TARGET_DIR` or `build.target-dir` puts it somewhere else than ./target)".to_string()
        } else {
            format!(
                "the original's command does not start in any case: check `old` in riir.toml (`{command}`): that the program and what runs it are installed, that the path is right, and that the file can be executed"
            )
        }
    }
}

/// What stopped both, when it is no matter of either command: a `before` that fails, say.
fn shared(never_ran: &[NeverRan]) -> Option<&str> {
    match never_ran {
        [a, b] if !a.of_the_command && !b.of_the_command && a.why == b.why => Some(&a.why),
        _ => None,
    }
}

/// The message of a run in which a program never ran.
pub(super) fn text(never_ran: &[NeverRan]) -> Option<String> {
    let said = match shared(never_ran) {
        Some(why) => format!(
            "Neither program could run in {}: {why}. Fix that first.",
            never_ran[0].of()
        ),
        None => {
            let all: Vec<String> = never_ran.iter().map(NeverRan::text).collect();
            all.join(" ")
        }
    };
    (!never_ran.is_empty()).then(|| format!("Nothing was compared. {said}"))
}

/// What the gate says to do about it.
pub(crate) fn fix(never_ran: &[NeverRan]) -> Option<String> {
    if let Some(why) = shared(never_ran) {
        return Some(format!(
            "neither program could run in any case, fix this first: {why}"
        ));
    }
    let all: Vec<String> = never_ran.iter().map(NeverRan::fix).collect();
    (!all.is_empty()).then(|| all.join("; "))
}

/// What each program has done so far.
#[derive(Default)]
pub(super) struct Watching([Seen; 2]);

#[derive(Default)]
struct Seen {
    ran: bool,
    /// Why it did not, the first time, and whether the command is at fault.
    not: Option<(String, bool)>,
}

impl Watching {
    pub(super) fn saw(&mut self, case: &CaseRun) {
        for (seen, run) in self.0.iter_mut().zip([&case.old, &case.new]) {
            if Ending::of(run) != Ending::NotStarted {
                seen.ran = true;
                continue;
            }
            if seen.not.is_some() {
                continue;
            }
            if let Some(e) = &run.spawn_error {
                seen.not = Some((e.clone(), false));
                continue;
            }
            let said = broken("", run).unwrap_or_default();
            let mut why = said.trim_start().to_string();
            // What `cargo riir http` says is in there already.
            if crate::http::why_nothing(run.code, &run.stderr).is_none()
                && let Some(line) = last_error(run)
            {
                why.push_str(": ");
                why.push_str(&line);
            }
            seen.not = Some((why, true));
        }
    }

    /// A program has not run yet: what failed so far may be no matter of the inputs.
    pub(super) fn waiting(&self) -> bool {
        self.0.iter().any(|seen| !seen.ran && seen.not.is_some())
    }

    pub(super) fn finish(self, opts: &DiffOptions, partial: bool) -> Vec<NeverRan> {
        let commands = [("old", &opts.old), ("new", &opts.new)];
        self.0
            .into_iter()
            .zip(commands)
            .filter(|(seen, _)| !seen.ran)
            .filter_map(|(seen, (program, command))| {
                let (why, of_the_command) = seen.not?;
                Some(NeverRan {
                    program,
                    command: command.clone(),
                    why,
                    of_the_command,
                    partial,
                })
            })
            .collect()
    }
}
