//! Running a program with its help option, for `cargo riir options`.
//!
//! It goes through the same shell, environment and time limit as a case, so that a `clean_env`
//! contract gets the help text it will get in a diff.

use super::exec::run_one;
use super::files::{OUT, Place};
use super::fresh;
use super::time::Limits;
use super::{CaseSpec, DiffOptions};
use anyhow::{Context, Result, bail};

/// The option each program is asked for its help with: `[diff] help`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Help {
    pub old: String,
    pub new: String,
}

/// Which program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Old,
    New,
}

/// What `side` prints for its help option: stdout, then stderr, because some programs (Go's
/// `flag`) print their usage on stderr. A help option that exits with an error still counts.
pub fn run_help(opts: &DiffOptions, side: Side) -> Result<String> {
    let Some(help) = &opts.help else {
        bail!("there is no `help` in [diff]: say how to ask the programs for their options");
    };
    let (template, flag) = match side {
        Side::Old => (&opts.old, &help.old),
        Side::New => (&opts.new, &help.new),
    };
    if template.is_empty() {
        bail!("the original is only recorded: its help can't be run");
    }
    let case = CaseSpec {
        name: "help".into(),
        args: flag.clone(),
        ..CaseSpec::default()
    };
    // A command that writes in `{out}` needs a directory to exist, even if help writes nothing. With
    // `cwd = "fresh"` it is also where the command starts, and `{root}` names the project.
    let scratch = (opts.fresh || template.contains(OUT))
        .then(|| std::env::temp_dir().join(format!("riir-help-{}-{:?}", std::process::id(), side)));
    if let Some(dir) = &scratch {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let place = Place {
        out: scratch.clone(),
        collects: false,
        cwd: scratch.clone().filter(|_| opts.fresh),
        root: opts.fresh.then(|| fresh::root(opts)),
        ..Place::default()
    };
    let limit = Limits::new(&case, opts).original();
    let run = run_one(template, &case, limit, opts, &place);
    if let Some(dir) = &scratch {
        let _ = std::fs::remove_dir_all(dir);
    }
    if let Some(e) = &run.spawn_error {
        bail!("`{template} {flag}` did not start: {e}");
    }
    if let Some(limit) = run.timed_out {
        bail!("`{template} {flag}` took more than {limit}");
    }
    // The shell says 126 or 127 when it can't start the program: that is no help text.
    if matches!(run.code, Some(126 | 127 | 9009)) {
        let said = String::from_utf8_lossy(&run.stderr);
        let said = said.trim();
        bail!(
            "the help command failed: `{template} {flag}` exited with {}{}",
            run.code.unwrap_or_default(),
            if said.is_empty() {
                String::new()
            } else {
                format!(": {said}")
            }
        );
    }
    let mut text = String::from_utf8_lossy(&run.stdout).into_owned();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&run.stderr));
    Ok(text)
}
