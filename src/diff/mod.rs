//! `cargo riir diff`: differential testing. Run the old and the new program on
//! the same cases and compare exit codes, stdout and (optionally) stderr.
//!
//! A case is a corpus file, or an entry of a `riir.toml` contract with its own
//! arguments, environment and stdin (see [`crate::contract`]).

mod cases;
mod compare;
mod console;
mod exec;
mod findings;
mod report;
mod signature;
#[cfg(test)]
mod tests;

pub use cases::{FINDINGS, collect_inputs};
pub(crate) use compare::{first_diff, prepare};
pub use console::print;
pub use findings::Shrunk;
pub use report::{
    ALL_BLIND, NOTHING_COMPARED, ONLY_EXIT_CODES, UNSTABLE, junit, markdown, skipped_seeds,
    speed_text,
};

use crate::evidence::{Collector, Comparison};
use anyhow::{Result, bail};
use cases::{accept_for, build_cases, clean, fuzz_cases};
use compare::{prints_nothing, silent_failure};
use exec::{quoted_placeholder, run_case};
use findings::{Failure, settle};
use regex::bytes::Regex;
use serde::{Deserialize, Serialize};
use signature::Signature;
use std::path::PathBuf;
use std::time::Duration;

/// One comparison: the same input, arguments and environment for both programs.
#[derive(Debug, Clone, Default)]
pub struct CaseSpec {
    /// Shown in reports and matched by [`Accept`] entries.
    pub name: String,
    /// Appended to both commands.
    pub args: String,
    /// Replaces `{}`, or is piped to stdin when the command has no `{}`. Without it, `{}` is dropped.
    pub input: Option<PathBuf>,
    /// Piped to stdin, whatever the command looks like.
    pub stdin: Option<PathBuf>,
    pub env: Vec<(String, String)>,
}

/// A difference kept on purpose. It is counted apart, never hidden.
#[derive(Debug, Clone)]
pub struct Accept {
    pub case: String,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct DiffOptions {
    /// Command for the original program. `{}` is replaced by the input path; without `{}` the input is piped to stdin.
    pub old: String,
    pub new: String,
    /// Corpus files or directories: one case per file.
    pub inputs: Vec<PathBuf>,
    pub cases: Vec<CaseSpec>,
    pub compare_stderr: bool,
    pub ignore_trailing_whitespace: bool,
    pub timeout: Duration,
    /// Times each side runs on each case, to measure speed and to check that it always answers the
    /// same. The old/new comparison uses the first run.
    pub runs: usize,
    /// Applied to both outputs before comparing (a timestamp, a temp path…).
    pub replace: Vec<(Regex, String)>,
    /// Numbers that differ by at most this much are equal (relative; absolute below 1).
    pub float_tolerance: Option<f64>,
    pub accept: Vec<Accept>,
    /// Commands run here, and relative paths start here. `None`: the current directory.
    pub dir: Option<PathBuf>,
    /// Extra cases made by mutating the corpus (see [`crate::fuzz`]). 0: none.
    pub fuzz: usize,
    /// Seed for the mutations; `None` picks one, and the report says which.
    pub seed: Option<u64>,
    /// Shrink the generated inputs that fail and save one example of each failure. Otherwise every
    /// one is saved as it was generated.
    pub shrink: bool,
}

impl Default for DiffOptions {
    fn default() -> Self {
        DiffOptions {
            old: String::new(),
            new: String::new(),
            inputs: Vec::new(),
            cases: Vec::new(),
            compare_stderr: false,
            ignore_trailing_whitespace: false,
            timeout: Duration::from_secs(10),
            runs: 3,
            replace: Vec::new(),
            float_tolerance: None,
            accept: Vec::new(),
            dir: None,
            fuzz: 0,
            seed: None,
            shrink: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Speed {
    Faster,
    Slower,
    /// The difference is no bigger than the noise, or there was only one run.
    Inconclusive,
}

#[derive(Debug, Clone, Serialize)]
pub struct FirstDiff {
    pub stream: String,
    pub line: usize,
    pub old: String,
    pub new: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CaseResult {
    /// The case name: the input path for corpus files.
    pub input: String,
    /// Same exit status and output.
    pub ok: bool,
    /// Why the difference is accepted, when it is.
    pub accepted: Option<String>,
    pub problems: Vec<String>,
    /// A program answered differently when it ran again on this same case.
    pub unstable: bool,
    pub first_diff: Option<FirstDiff>,
    pub old_ms: f64,
    pub new_ms: f64,
    /// Set for generated cases: where they came from and where a failing one was saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fuzz: Option<FuzzCase>,
}

impl CaseResult {
    /// Sorts failing cases by how much they add: first the corpus and one generated input of each
    /// kind, then more examples of a kind, then the ones that were not worth saving.
    pub fn novelty(&self) -> u8 {
        match &self.fuzz {
            Some(f) if f.same_as.is_some() => 1 + u8::from(f.saved.is_none()),
            _ => 0,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FuzzCase {
    /// The corpus case it was mutated from.
    pub from: String,
    pub mutations: Vec<String>,
    /// The failing input, kept so it can join the corpus. Only some examples of each kind of
    /// failure are kept, and shrunk first, unless shrinking is off.
    pub saved: Option<String>,
    /// How it fails, without what is particular to this input.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub signature: Option<String>,
    /// The case that stands for all the ones that fail this way, when it is another one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub same_as: Option<String>,
    /// The saved input, if it is smaller than the generated one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub shrunk: Option<Shrunk>,
    /// Why the saved input is the generated one, when it should have been shrunk.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_shrunk: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FuzzSummary {
    /// `--seed` with this value replays the same inputs.
    pub seed: u64,
    pub requested: usize,
    /// Fewer than requested when the corpus is too small to yield that many distinct inputs.
    pub generated: usize,
    /// Corpus cases used as seeds.
    pub seeds: usize,
    /// Accepted cases left out of the seeds: their mutants would repeat the accepted difference.
    pub accepted_skipped: usize,
    pub matched: usize,
    pub failed: usize,
    /// How many different ways of failing there are among them (see [`FuzzCase::signature`]).
    pub kinds: usize,
    /// Where failing inputs were saved, if any failed.
    pub findings: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiffReport {
    pub old: String,
    pub new: String,
    pub total: usize,
    pub matched: usize,
    /// Cases that differ in a way the contract accepts.
    pub accepted: usize,
    /// Cases that differ. The command fails when this is not zero.
    pub failed: usize,
    /// Both programs failed without output on every case that would have matched, so those cases
    /// count as failed: a wrong path or flag makes any two programs agree on nothing.
    pub nothing_compared: bool,
    /// Nothing failed, but no matching case printed anything: only exit codes were compared.
    pub only_exit_codes: bool,
    /// What a match means under this contract's rules.
    pub comparison: Comparison,
    /// Accept entries that no longer match a difference.
    pub stale_accepts: Vec<String>,
    pub old_total_ms: f64,
    pub new_total_ms: f64,
    /// old / new wall time. > 1 means the new program is faster.
    pub speedup: Option<f64>,
    pub speed: Option<Speed>,
    pub runs: usize,
    pub cases: Vec<CaseResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fuzz: Option<FuzzSummary>,
}

impl DiffReport {
    /// The cases that differ and are not accepted, the ones that say something new first.
    pub fn failing(&self) -> Vec<&CaseResult> {
        let mut failing: Vec<&CaseResult> = self
            .cases
            .iter()
            .filter(|c| !c.ok && c.accepted.is_none())
            .collect();
        failing.sort_by_key(|c| c.novelty());
        failing
    }

    /// A failing case where a program changed its answer.
    pub fn has_unstable(&self) -> bool {
        self.cases
            .iter()
            .any(|c| c.unstable && c.accepted.is_none())
    }
}

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort_unstable();
    let mid = v.len() / 2;
    match v.len() % 2 {
        0 if mid > 0 => (v[mid - 1] + v[mid]) / 2,
        _ => v.get(mid).copied().unwrap_or_default(),
    }
}

/// A claim needs every round to agree by more than this, and at least a millisecond per input.
const NOISE_RATIO: f64 = 1.1;
const NOISE_PER_CASE: Duration = Duration::from_millis(1);

/// `rounds` holds the total (old, new) time of each repetition over all inputs.
fn judge(rounds: &[(Duration, Duration)], inputs: usize) -> Speed {
    let enough = NOISE_PER_CASE * inputs as u32;
    let beats = |fast: Duration, slow: Duration| {
        slow.as_secs_f64() > fast.as_secs_f64() * NOISE_RATIO && slow - fast > enough
    };
    if rounds.len() < 2 {
        Speed::Inconclusive
    } else if rounds.iter().all(|&(old, new)| beats(new, old)) {
        Speed::Faster
    } else if rounds.iter().all(|&(old, new)| beats(old, new)) {
        Speed::Slower
    } else {
        Speed::Inconclusive
    }
}

pub fn run(opts: &DiffOptions) -> Result<DiffReport> {
    if quoted_placeholder(&opts.old) || quoted_placeholder(&opts.new) {
        bail!("don't put quotes around {{}}: the input path is already passed safely quoted");
    }
    let mut specs = build_cases(opts)?;
    let corpus = specs.len();
    let fuzzed = if opts.fuzz > 0 {
        Some(fuzz_cases(opts, &specs)?)
    } else {
        None
    };
    if let Some(f) = &fuzzed {
        specs.extend(f.cases.iter().map(|c| c.0.clone()));
    }
    let mut cases: Vec<CaseResult> = Vec::with_capacity(specs.len());
    // Per case: what to report if it turns out that no case compared anything.
    let mut silent: Vec<Option<Vec<String>>> = Vec::with_capacity(specs.len());
    let mut printed = false;
    let mut evidence = Collector::new(opts);
    let (mut old_total, mut new_total) = (Duration::ZERO, Duration::ZERO);
    let runs = opts.runs.max(1);
    let mut rounds = vec![(Duration::ZERO, Duration::ZERO); runs];
    let mut timed = 0;
    let mut failures = Vec::new();

    for (index, case) in specs.iter().enumerate() {
        // Generated cases run once: they are there to find differences, and would skew the speed
        // with odd inputs.
        let generated = index >= corpus;
        let ran = run_case(case, index, if generated { 1 } else { runs }, opts);
        let (old, new, times) = (&ran.old, &ran.new, &ran.times);
        let old_time = median(times.iter().map(|t| t.0).collect());
        let new_time = median(times.iter().map(|t| t.1).collect());
        if ran.complete && !generated {
            timed += 1;
            old_total += old_time;
            new_total += new_time;
            rounds.truncate(times.len());
            for (total, t) in rounds.iter_mut().zip(times) {
                total.0 += t.0;
                total.1 += t.1;
            }
        }

        let (problems, first_diff) = compare::problems(&ran, opts);
        let ok = problems.is_empty();
        if ok {
            let streams: Vec<_> = compare::compared(&ran, opts)
                .into_iter()
                .map(|(_, old, new)| (old, new))
                .collect();
            evidence.matched(&case.name, &streams, generated);
        }
        // An accepted difference says nothing about the cases that match.
        printed |= ok && !(prints_nothing(old, opts) && prints_nothing(new, opts));
        silent.push(if ok {
            silent_failure(old, new, opts)
        } else {
            None
        });
        let fuzz = fuzzed.as_ref().filter(|_| generated).map(|f| {
            let (_, from, ops, _) = &f.cases[index - corpus];
            FuzzCase {
                from: from.clone(),
                mutations: ops.clone(),
                ..FuzzCase::default()
            }
        });
        let accepted = accept_for(opts, &case.name).filter(|_| !ok);
        if fuzz.is_some()
            && accepted.is_none()
            && let Some(signature) = Signature::of(&ran, opts)
        {
            failures.push(Failure {
                i: index - corpus,
                signature,
                took: (old_time, new_time),
            });
        }
        cases.push(CaseResult {
            input: case.name.clone(),
            ok,
            accepted: accepted.map(|a| a.reason.clone()),
            problems,
            unstable: !ran.changes.is_empty(),
            first_diff,
            old_ms: old_time.as_secs_f64() * 1000.0,
            new_ms: new_time.as_secs_f64() * 1000.0,
            fuzz,
        });
    }

    if let Some(f) = &fuzzed {
        settle(opts, f, &failures, &mut cases[corpus..]);
    }

    // Nothing failed, and nothing was compared either: not one match has an output behind it.
    let nothing_compared = cases.iter().any(|c| c.ok)
        && cases.iter().zip(&silent).all(|(c, quiet)| {
            if c.ok {
                quiet.is_some()
            } else {
                c.accepted.is_some()
            }
        });
    if nothing_compared {
        for (c, quiet) in cases.iter_mut().zip(silent) {
            if let Some(problems) = quiet {
                c.ok = false;
                c.problems = problems;
                c.accepted = accept_for(opts, &c.input).map(|a| a.reason.clone());
            }
        }
    }

    // An accepted difference that is gone, or that names no case, is a contract out of date.
    let stale_accepts = opts
        .accept
        .iter()
        .filter_map(
            |a| match cases.iter().find(|c| clean(&c.input) == clean(&a.case)) {
                None => Some(format!("`{}`: no case has this name", a.case)),
                Some(c) if c.ok => Some(format!(
                    "`{}`: no longer differs, remove the accept entry",
                    a.case
                )),
                Some(_) => None,
            },
        )
        .collect();

    let fuzz = fuzzed.as_ref().map(|f| {
        let generated = &cases[corpus..];
        let failed: Vec<&CaseResult> = generated
            .iter()
            .filter(|c| !c.ok && c.accepted.is_none())
            .collect();
        FuzzSummary {
            seed: f.seed,
            requested: opts.fuzz,
            generated: generated.len(),
            seeds: f.seeds,
            accepted_skipped: f.accepted_skipped,
            matched: generated.iter().filter(|c| c.ok).count(),
            failed: failed.len(),
            kinds: failed
                .iter()
                .filter(|c| c.fuzz.as_ref().is_some_and(|z| z.same_as.is_none()))
                .count(),
            findings: failed
                .iter()
                .any(|c| c.fuzz.as_ref().is_some_and(|z| z.saved.is_some()))
                .then(|| FINDINGS.to_string()),
        }
    });
    let matched = cases.iter().filter(|c| c.ok).count();
    let accepted = cases.iter().filter(|c| c.accepted.is_some()).count();
    let new_ms = new_total.as_secs_f64() * 1000.0;
    Ok(DiffReport {
        old: opts.old.clone(),
        new: opts.new.clone(),
        total: cases.len(),
        matched,
        accepted,
        failed: cases.len() - matched - accepted,
        nothing_compared,
        only_exit_codes: matched > 0 && matched + accepted == cases.len() && !printed,
        comparison: evidence.finish(),
        stale_accepts,
        old_total_ms: old_total.as_secs_f64() * 1000.0,
        new_total_ms: new_ms,
        // Speed means nothing if not a single output matches.
        speedup: (matched > 0 && new_ms > 0.0).then(|| old_total.as_secs_f64() * 1000.0 / new_ms),
        speed: (matched > 0 && new_ms > 0.0).then(|| judge(&rounds, timed)),
        runs: rounds.len(),
        cases,
        fuzz,
    })
}
