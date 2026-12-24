//! The environment both programs run in.
//!
//! Dates, sorting, messages and the width of a table depend on the machine, so an output can match
//! on a laptop and differ in CI. A contract can set variables for every case (`[diff.env]`) and
//! leave out what each machine brings (`clean_env`).

use super::files::{OUT, Place};
use super::fresh::ROOT;
use super::{CaseSpec, DiffOptions};
use std::process::Command;

/// What `clean_env` keeps: where the programs, their libraries, the home and the temporary files are.
#[cfg(not(windows))]
const KEPT: &[&str] = &["PATH", "LD_LIBRARY_PATH", "HOME", "TMPDIR"];

/// The same on Windows, where many programs do not start without these.
#[cfg(windows)]
const KEPT: &[&str] = &[
    "PATH",
    "PATHEXT",
    "COMSPEC",
    "SYSTEMROOT",
    "SYSTEMDRIVE",
    "WINDIR",
    "PROGRAMDATA",
    "PROGRAMFILES",
    "PROGRAMFILES(X86)",
    "USERPROFILE",
    "APPDATA",
    "LOCALAPPDATA",
    "TEMP",
    "TMP",
];

/// What `clean_env` sets. Leaving `TZ` out would not do: programs then read the machine's own time
/// zone. The locale is `LANG` and not `LC_ALL`, which would silently win over a case that sets `LANG`.
const FIXED: [(&str, &str); 4] = [
    ("TZ", "UTC"),
    ("LANG", "C"),
    ("COLUMNS", "80"),
    ("TERM", "dumb"),
];

/// Set the environment of one case: the machine's or a clean one, then the contract's variables,
/// then the case's own. In both, `{out}` is the directory of the run and `{root}` the project. What
/// the case unsets goes last.
pub(super) fn apply(command: &mut Command, case: &CaseSpec, opts: &DiffOptions, place: &Place) {
    let out = place.out.as_deref();
    if opts.clean_env {
        command.env_clear();
        command.envs(
            KEPT.iter()
                .filter_map(|name| Some((name, std::env::var_os(name)?))),
        );
        command.envs(FIXED);
    }
    for (name, value) in opts.env.iter().chain(&case.env) {
        let mut value = value.clone();
        if let Some(out) = out {
            value = value.replace(OUT, &out.to_string_lossy());
        }
        if let Some(root) = &place.root {
            value = value.replace(ROOT, &root.to_string_lossy());
        }
        command.env(name, value);
    }
    for name in &case.unset {
        command.env_remove(name);
    }
    // Paths travel in variables, so a hostile file name is never parsed by the shell. They go
    // last: no contract can make a case run on another file than the one in the report.
    if let Some(input) = &case.input {
        // The program does not start where the input is relative to.
        match &place.root {
            Some(root) => command.env("RIIR_INPUT", root.join(input)),
            None => command.env("RIIR_INPUT", input),
        };
    }
    if let Some(out) = out {
        command.env("RIIR_OUT", out);
    }
    if let Some(root) = &place.root {
        command.env("RIIR_ROOT", root);
    }
}
