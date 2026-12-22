//! Running part of a contract: `--case`, `--failed` and `--fail-fast`.
//!
//! They are for fixing a port, not for approving it. The report of a run that left something out
//! carries a [`Partial`], which every format shows and which rules out exit status 0.

use super::cases::clean;
use super::exec::at;
use super::{CaseSpec, DiffOptions, DiffReport};
use anyhow::{Context, Result, bail};
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// The cases that failed last time, for `--failed`.
pub const FAILED: &str = ".riir/failed.json";

/// Which cases to run. The default is all of them.
#[derive(Debug, Clone, Default)]
pub struct Selection {
    /// Names, or patterns where `*` is any text and `?` one character. Empty: every case.
    pub cases: Vec<String>,
    /// Only the cases that failed last time, or every case if none did.
    pub failed: bool,
    /// Stop at the first difference that is not accepted.
    pub fail_fast: bool,
}

impl Selection {
    /// The run may leave cases out.
    pub fn narrows(&self) -> bool {
        !self.cases.is_empty() || self.failed || self.fail_fast
    }
}

/// What a run left out.
#[derive(Debug, Clone, Serialize)]
pub struct Partial {
    pub ran: usize,
    pub not_run: usize,
    /// The flags that left cases out.
    pub by: Vec<String>,
    /// The cases of the contract that did not run. Generated ones have no name worth listing.
    #[serde(skip)]
    pub names: Vec<String>,
}

impl Partial {
    /// `names` and `generated` are the cases that did not run. `None` when there are none.
    pub(super) fn new(
        opts: &DiffOptions,
        ran: usize,
        names: Vec<String>,
        generated: usize,
        stopped: bool,
    ) -> Option<Partial> {
        let not_run = names.len() + generated;
        if not_run == 0 {
            return None;
        }
        let select = &opts.select;
        let mut by: Vec<String> = select.cases.iter().map(|c| case_flag(c)).collect();
        if select.failed {
            by.push("--failed".to_string());
        }
        if stopped {
            by.push("--fail-fast".to_string());
        }
        Some(Partial {
            ran,
            not_run,
            by,
            names,
        })
    }

    /// `12 of 340 cases ran (--failed)`
    pub fn text(&self) -> String {
        format!(
            "{} of {} cases ran ({})",
            self.ran,
            self.ran + self.not_run,
            self.by.join(", ")
        )
    }
}

fn case_flag(pattern: &str) -> String {
    format!("--case '{pattern}'")
}

/// The flags that bring the same generated inputs back. Without the `--case` of that run they would
/// be mutated from other files: other inputs, and a pass that proves nothing about the failing ones.
pub(super) fn replay(requested: usize, seed: u64, cases: &[String]) -> String {
    let mut flags = format!("--fuzz {requested} --seed {seed}");
    for pattern in cases {
        flags.push(' ');
        flags.push_str(&case_flag(pattern));
    }
    flags
}

pub(super) fn glob(pattern: &str) -> Result<Regex> {
    let mut re = String::from("(?s)^");
    for c in clean(pattern).chars() {
        match c {
            '*' => re.push_str(".*"),
            '?' => re.push('.'),
            c => re.push_str(&regex::escape(c.encode_utf8(&mut [0; 4]))),
        }
    }
    re.push('$');
    Regex::new(&re).with_context(|| format!("invalid pattern `{pattern}`"))
}

/// Split the contract's cases into the ones to run and the names of the others.
pub(super) fn pick(
    specs: Vec<CaseSpec>,
    opts: &DiffOptions,
) -> Result<(Vec<CaseSpec>, Vec<String>)> {
    let names: Vec<String> = specs.iter().map(|c| clean(&c.name)).collect();
    let mut keep: HashSet<&str> = names.iter().map(String::as_str).collect();
    if !opts.select.cases.is_empty() {
        keep.clear();
        for pattern in &opts.select.cases {
            let re = glob(pattern)?;
            let mut found = names.iter().filter(|n| re.is_match(n)).peekable();
            // Every pattern must find something: a typo would leave out what it was meant to run.
            if found.peek().is_none() {
                bail!("no case matches `{pattern}`. {}", some_of(&names));
            }
            keep.extend(found.map(String::as_str));
        }
    }
    let last = if opts.select.failed {
        LastFailed::load(opts)?
    } else {
        LastFailed::default()
    };
    let failed: HashSet<&str> = last
        .cases
        .iter()
        .filter_map(|name| keep.get(name.as_str()).copied())
        .collect();
    if !failed.is_empty() {
        keep = failed;
    } else if let Some(g) = &last.generated {
        bail!(
            "no case of the contract failed last time, but {} generated input(s) did: replay them with {}",
            g.failed,
            replay(g.requested, g.seed, &g.cases)
        );
    }
    let (run, left_out): (Vec<_>, Vec<_>) = specs
        .into_iter()
        .zip(&names)
        .partition(|(_, name)| keep.contains(name.as_str()));
    Ok((
        run.into_iter().map(|(spec, _)| spec).collect(),
        left_out.into_iter().map(|(spec, _)| spec.name).collect(),
    ))
}

fn some_of(names: &[String]) -> String {
    const SHOWN: usize = 5;
    let more = names.len().saturating_sub(SHOWN);
    format!(
        "The contract has: {}{}",
        names[..names.len() - more].join(", "),
        if more > 0 {
            format!(" and {more} more")
        } else {
            String::new()
        }
    )
}

#[derive(Default, Serialize, Deserialize, PartialEq)]
struct LastFailed {
    cases: Vec<String>,
    /// Generated inputs are not cases of the contract: a seed brings them back, not a name.
    generated: Option<Generated>,
}

#[derive(Serialize, Deserialize, PartialEq)]
struct Generated {
    requested: usize,
    seed: u64,
    failed: usize,
    /// The `--case` patterns of that run: they decide which files the inputs are mutated from.
    cases: Vec<String>,
}

impl LastFailed {
    fn path(opts: &DiffOptions) -> PathBuf {
        at(opts.dir.as_deref(), Path::new(FAILED))
    }

    fn load(opts: &DiffOptions) -> Result<Self> {
        let path = Self::path(opts);
        match std::fs::read_to_string(&path) {
            Ok(text) => serde_json::from_str(&text)
                .with_context(|| format!("{} is damaged: delete it", path.display())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
        }
    }
}

/// Note which cases failed, for a later `--failed`. What a partial run left out keeps its place on
/// the list: nobody showed that it is fixed.
pub fn remember(opts: &DiffOptions, report: &DiffReport) -> Result<()> {
    let before = LastFailed::load(opts).unwrap_or_default();
    let pending: HashSet<String> = report
        .partial
        .iter()
        .flat_map(|p| p.names.iter().map(|n| clean(n)))
        .collect();
    // What just broke comes before what never worked.
    let new = report.cases.iter().any(|c| c.fuzz.is_none() && c.fails());
    let failing = report
        .cases
        .iter()
        .filter(|c| c.fuzz.is_none() && if new { c.fails() } else { c.known.is_some() })
        .map(|c| clean(&c.input));
    let cases = failing
        .chain(
            before
                .cases
                .iter()
                .filter(|c| pending.contains(*c))
                .cloned(),
        )
        .collect();
    let generated = match &report.fuzz {
        Some(f) if f.failed > 0 => Some(Generated {
            requested: f.requested,
            seed: f.seed,
            failed: f.failed,
            cases: opts.select.cases.clone(),
        }),
        // Only the same inputs, all of them, show that the failing ones are fixed.
        Some(f) if f.not_run == 0 => before.generated.filter(|g| {
            g.seed != f.seed || g.requested > f.requested || g.cases != opts.select.cases
        }),
        _ => before.generated,
    };
    let now = LastFailed { cases, generated };
    let path = LastFailed::path(opts);
    if now == LastFailed::default() && !path.exists() {
        return Ok(());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    std::fs::write(&path, serde_json::to_string(&now)? + "\n")
        .with_context(|| format!("cannot write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn patterns_match_whole_names() {
        let matches = |pattern: &str, name: &str| glob(pattern).unwrap().is_match(&clean(name));
        assert!(matches("corpus/*", "corpus/deep/a.txt"));
        assert!(matches("./corpus/a.txt", "corpus/a.txt"));
        assert!(matches("*.txt", "./a\nb.txt"));
        assert!(!matches("a.txt", "corpus/a.txt"));
        assert!(!matches("a?txt", "a.b.txt"));
        // Names are free text: only `*` and `?` are special.
        assert!(matches("a [b] (c)+ {d}?", "a [b] (c)+ {d}?"));
        assert!(!matches("a.txt", "a-txt"));
        assert_eq!(matches("corpus/a.txt", "corpus\\a.txt"), cfg!(windows));
    }
}
