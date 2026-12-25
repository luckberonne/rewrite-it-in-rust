//! What a run covered, for the lines before the verdict.
//!
//! "Parity holds on every input" is true of the inputs that ran, under the conditions they ran
//! in. A port that reads only the first 64 KiB, or that depends on the time zone, passes a run
//! that never had a big input or another zone, and nothing in the report said so. These lines
//! state what the run had, and say what is evidently thin. They never fail a run.

use super::conditions::Conditions;
use super::exec::at;
use super::{CaseSpec, DiffOptions};
use crate::options;
use serde::Serialize;
use std::path::Path;

/// An input under this size cannot show a port that reads only a first block (a 64 KiB buffer is
/// the usual one).
const BIG: u64 = 64 * 1024;

/// Below this many cases, `--fuzz` is the next thing to try. Above it, the contract is probably
/// somebody's work, and the hint would be noise.
const FEW: usize = 100;

/// The most hints a report gives.
const HINTS: usize = 3;

#[derive(Debug, Clone, Default, Serialize)]
pub struct Coverage {
    /// Cases that ran, generated ones included.
    pub cases: usize,
    /// Of them, made by `--fuzz`.
    pub generated: usize,
    /// Bytes of the biggest input file of any case. `None`: no case has one.
    pub largest_input_bytes: Option<u64>,
    /// Options the original documents, when `help` is in the contract and could be run.
    pub options_documented: Option<usize>,
    /// Of them, the ones a case runs (or `--fuzz`, when it was used).
    pub options_run: Option<usize>,
    /// What `clean_env` fixed, as `TZ=UTC`: a port that depends on it passes.
    pub fixed_by_clean_env: Vec<String>,
    /// The contract says `inputs_read_only = true`, so `--jobs` trusts the programs with them.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub inputs_read_only: bool,
    /// What is evidently thin, at most three. Empty on a run that has no reason to say more.
    pub hints: Vec<String>,
}

impl Coverage {
    /// Before the cases run: what the inputs are.
    pub(super) fn measure(opts: &DiffOptions, specs: &[CaseSpec], generated: usize) -> Self {
        let largest = specs
            .iter()
            .flat_map(|c| c.input.iter().chain(&c.stdin))
            .map(|f| size(&at(opts.dir.as_deref(), f)))
            .max()
            .filter(|&bytes| bytes > 0);
        let conditions = Conditions::of(opts);
        let fixed = if opts.clean_env {
            conditions
                .locale
                .iter()
                .filter(|s| s.from == "contract" && ["TZ", "LANG"].contains(&s.name.as_str()))
                .filter(|s| !opts.env.iter().any(|(name, _)| *name == s.name))
                .filter_map(|s| Some(format!("{}={}", s.name, s.value.as_deref()?)))
                .collect()
        } else {
            Vec::new()
        };
        Coverage {
            cases: specs.len(),
            generated,
            largest_input_bytes: largest,
            fixed_by_clean_env: fixed,
            inputs_read_only: opts.inputs_read_only,
            ..Coverage::default()
        }
    }

    /// After them: how many cases ran, the options, and what is thin. A run that failed or was
    /// cut short gets no hints: the differences are the news.
    pub(super) fn finish(&mut self, opts: &DiffOptions, ran: usize, clean: bool) {
        self.cases = ran;
        self.generated = self.generated.min(ran);
        self.read_options(opts);
        if clean {
            self.hints = self.advise(opts);
        }
    }

    /// The options that cases run (in `args` or in `steps`), when the help can be read.
    fn read_options(&mut self, opts: &DiffOptions) {
        if opts.help.is_none() {
            return;
        }
        if let Some((run, documented)) = options::tally(opts) {
            self.options_documented = Some(documented);
            self.options_run = Some(run);
        }
    }

    fn advise(&self, opts: &DiffOptions) -> Vec<String> {
        let mut hints = Vec::new();
        if let Some(bytes) = self.largest_input_bytes.filter(|&b| b < BIG) {
            hints.push(format!(
                "every input is under 64 KiB (largest: {}): a port that reads only part of a big file passes. Add one big input.",
                human(bytes)
            ));
        }
        let zone = self
            .fixed_by_clean_env
            .iter()
            .find(|v| v.starts_with("TZ="));
        if zone.is_some()
            && !opts
                .cases
                .iter()
                .any(|c| c.env.iter().any(|(n, _)| n == "TZ"))
        {
            hints.push(
                "one time zone only: add a case with `env = { TZ = \"America/Argentina/Buenos_Aires\" }` if the program reads the zone."
                    .to_string(),
            );
        }
        if let (Some(run), Some(all)) = (self.options_run, self.options_documented)
            && run < all
        {
            hints.push(format!(
                "{} of {all} options in the help are run by no case: `cargo riir options` lists them.",
                all - run
            ));
        }
        let corpus = self.cases - self.generated;
        // Under 30 inputs the report already says so, with the same advice.
        if opts.fuzz == 0 && (30..FEW).contains(&corpus) {
            hints
                .push("`--fuzz` was not used: add `--fuzz 200` to try inputs nobody wrote.".into());
        }
        hints.truncate(HINTS);
        hints
    }

    /// One or two short lines: what the run had, and what the environment fixed.
    pub fn lines(&self) -> Vec<String> {
        if self.cases == 0 {
            return Vec::new();
        }
        let mut parts = vec![match self.generated {
            0 => format!("{} case(s)", self.cases),
            g => format!("{} case(s), {g} of them generated", self.cases),
        }];
        if let Some(bytes) = self.largest_input_bytes {
            parts.push(format!("largest input {}", human(bytes)));
        }
        if let (Some(run), Some(all)) = (self.options_run, self.options_documented) {
            parts.push(format!("{run} of {all} options run"));
        }
        let mut lines = vec![format!("ran {}", parts.join(" · "))];
        if !self.fixed_by_clean_env.is_empty() {
            let them = match self.fixed_by_clean_env.len() {
                1 => "it",
                _ => "them",
            };
            lines.push(format!(
                "clean_env fixed {}: a port that depends on {them} passes",
                self.fixed_by_clean_env.join(" ")
            ));
        }
        if self.inputs_read_only {
            lines.push(
                "inputs_read_only is on: --jobs runs cases that share an input together, and a lock or a cache for one is not seen".into(),
            );
        }
        lines
    }
}

/// `293 B`, `128 KiB`, `3.5 MiB`.
fn human(bytes: u64) -> String {
    const KIB: u64 = 1024;
    match bytes {
        b if b < KIB => format!("{b} B"),
        b if b < KIB * KIB => format!("{} KiB", b.div_ceil(KIB)),
        b => format!("{:.1} MiB", b as f64 / (KIB * KIB) as f64),
    }
}

/// The bytes of a file, or of everything in a folder. What can't be read counts for nothing.
fn size(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };
    if !meta.is_dir() {
        return meta.len();
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return 0;
    };
    entries
        .flatten()
        .fold(0, |sum, e| sum.saturating_add(size(&e.path())))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_read_like_people_say_them() {
        assert_eq!(human(293), "293 B");
        assert_eq!(human(1025), "2 KiB");
        assert_eq!(human(3 * 1024 * 1024 + 512 * 1024), "3.5 MiB");
    }

    #[test]
    fn a_container_command_is_known_by_its_first_word() {
        use crate::diff::starts_container;
        assert!(starts_container("docker run --rm img {}"));
        assert!(starts_container("  podman exec c prog"));
        assert!(!starts_container("./docker-like {}"));
        assert!(!starts_container("python3 docker.py"));
    }

    #[test]
    fn a_run_without_cases_has_no_lines() {
        assert!(Coverage::default().lines().is_empty());
    }

    #[test]
    fn the_lines_say_what_was_fixed() {
        let c = Coverage {
            cases: 22,
            generated: 20,
            largest_input_bytes: Some(293),
            fixed_by_clean_env: vec!["LANG=C".into(), "TZ=UTC".into()],
            ..Coverage::default()
        };
        let lines = c.lines();
        assert_eq!(
            lines[0],
            "ran 22 case(s), 20 of them generated · largest input 293 B"
        );
        assert!(lines[1].contains("LANG=C TZ=UTC"), "{lines:?}");
    }

    #[test]
    fn one_fixed_variable_is_called_it() {
        let one = Coverage {
            cases: 3,
            fixed_by_clean_env: vec!["TZ=UTC".into()],
            ..Coverage::default()
        };
        assert_eq!(
            one.lines()[1],
            "clean_env fixed TZ=UTC: a port that depends on it passes"
        );
        let two = Coverage {
            fixed_by_clean_env: vec!["TZ=UTC".into(), "LANG=C".into()],
            ..one
        };
        assert!(two.lines()[1].ends_with("depends on them passes"));
    }
}
