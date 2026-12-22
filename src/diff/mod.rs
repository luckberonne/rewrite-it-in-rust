//! `cargo riir diff`: differential testing. Run the old and the new program on
//! the same cases and compare exit codes, stdout and (optionally) stderr.
//!
//! A case is a corpus file, or an entry of a `riir.toml` contract with its own
//! arguments, environment and stdin (see [`crate::contract`]).

mod cases;
mod compare;
mod console;
mod env;
mod exec;
mod files;
mod input;
mod report;
mod select;
mod spelling;
#[cfg(test)]
mod tests;
mod tree;
mod watch;
mod written;

pub use cases::{FINDINGS, collect_inputs};
pub(crate) use compare::{first_diff, prepare};
pub use console::print;
pub use files::{FileRules, Ignore};
pub use report::{
    ALL_BLIND, NOTHING_COMPARED, ONLY_EXIT_CODES, UNSTABLE, junit, markdown, skipped_seeds,
    speed_text,
};
pub use select::{Partial, Selection, remember};
pub(crate) use written::Written;
pub use written::{FileDiff, FileProblem};

use crate::evidence::{Collector, Comparison};
use anyhow::{Result, bail};
use cases::{accept_for, build_cases, clean, fuzz_cases, save_finding};
use compare::{leaves_nothing, silent_failure};
use exec::{quoted_placeholder, run_case};
use files::Files;
use regex::bytes::Regex;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;
use watch::Watch;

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
    /// Variables for every case. A case's own `env` wins.
    pub env: Vec<(String, String)>,
    /// Start from the same small environment on every machine, instead of inheriting this one's.
    pub clean_env: bool,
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
    /// The files the programs write, besides those in `{out}`.
    pub files: FileRules,
    /// The part of the contract to run.
    pub select: Selection,
}

impl Default for DiffOptions {
    fn default() -> Self {
        DiffOptions {
            old: String::new(),
            new: String::new(),
            inputs: Vec::new(),
            cases: Vec::new(),
            env: Vec::new(),
            clean_env: false,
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
            files: FileRules::default(),
            select: Selection::default(),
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
    /// The files that differ, among those the programs wrote.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<FileDiff>,
    pub old_ms: f64,
    pub new_ms: f64,
    /// Set for generated cases: where they came from and where a failing one was saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fuzz: Option<FuzzCase>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FuzzCase {
    /// The corpus case it was mutated from.
    pub from: String,
    pub mutations: Vec<String>,
    /// The failing input, kept so it can join the corpus.
    pub saved: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FuzzSummary {
    /// `--seed` with this value replays the same inputs, with the same `--fuzz` and `--case`.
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
    /// Left out by `--fail-fast`.
    pub not_run: usize,
    /// The flags that bring these inputs back.
    pub replay: String,
    /// Where failing inputs were saved, if any failed.
    pub findings: Option<String>,
}

/// The files the programs wrote, over all cases.
#[derive(Debug, Clone, Default, Serialize)]
pub struct FilesSummary {
    pub compared: usize,
    /// Cases with at least one of them.
    pub cases: usize,
    /// Left out by the contract.
    pub ignored: usize,
    /// Cases whose input a program edited. Every run starts from the original.
    pub edited_inputs: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiffReport {
    pub old: String,
    pub new: String,
    /// Every case, also the ones that did not run.
    pub total: usize,
    pub matched: usize,
    /// Cases that differ in a way the contract accepts.
    pub accepted: usize,
    /// Cases that differ. The command fails when this is not zero.
    pub failed: usize,
    /// `None`: every case ran. Otherwise the numbers above say nothing about the rest.
    pub partial: Option<Partial>,
    /// Both programs failed without output on every case that would have matched, so those cases
    /// count as failed: a wrong path or flag makes any two programs agree on nothing. A partial run
    /// only warns: the cases that show the commands work may be among the ones left out.
    pub nothing_compared: bool,
    /// Nothing failed, but no matching case printed anything: only exit codes were compared.
    pub only_exit_codes: bool,
    /// What a match means under this contract's rules.
    pub comparison: Comparison,
    /// Set when the contract compares files, or the programs edit their inputs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<FilesSummary>,
    /// New or changed files where the commands ran, or next to their inputs, that nobody compared.
    pub uncompared_files: Vec<String>,
    /// Inputs of other cases, or files for stdin, that a program changed: they are not put back.
    pub changed_inputs: Vec<String>,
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
    /// The contract holds: every case ran, and none differs.
    pub fn passed(&self) -> bool {
        self.failed == 0 && self.partial.is_none()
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

/// A case that fails because the contract compares something that no case writes.
fn never_written(output: &files::Output<'_>) -> CaseResult {
    CaseResult {
        input: "[diff.files]".to_string(),
        ok: false,
        accepted: None,
        problems: vec![output.never_written()],
        unstable: false,
        first_diff: None,
        files: Vec::new(),
        old_ms: 0.0,
        new_ms: 0.0,
        fuzz: None,
    }
}

pub fn run(opts: &DiffOptions) -> Result<DiffReport> {
    if let Some(it) = quoted_placeholder(&opts.old).or_else(|| quoted_placeholder(&opts.new)) {
        bail!("don't put quotes around {it}: the path is already passed safely quoted");
    }
    let (mut specs, mut left_out) = select::pick(build_cases(opts)?, opts)?;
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
    let files = Files::new(opts, &specs)?;
    let watch = Watch::new(opts, &specs[..corpus]);
    let mut summary = FilesSummary::default();
    // What the contract compares and no case has written so far.
    let mut unwritten = files.outputs();
    let mut evidence = Collector::new(opts, files.compares());
    let (mut old_total, mut new_total) = (Duration::ZERO, Duration::ZERO);
    let runs = opts.runs.max(1);
    let mut rounds = vec![(Duration::ZERO, Duration::ZERO); runs];
    let mut timed = 0;

    for (index, case) in specs.iter().enumerate() {
        // Generated cases run once: they are there to find differences, and would skew the speed
        // with odd inputs.
        let generated = index >= corpus;
        let ran = run_case(case, index, if generated { 1 } else { runs }, opts, &files);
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

        let written = files.judge(&ran);
        summary.compared += written.compared;
        summary.cases += usize::from(written.compared > 0);
        summary.ignored += written.ignored;
        if old.files.edits_input() || new.files.edits_input() {
            summary.edited_inputs += 1;
            evidence.compares_files();
        }
        unwritten.retain(|output| !files.wrote(&ran, output));
        let (problems, first_diff) = compare::problems(&ran, &written, opts);
        let ok = problems.is_empty();
        if ok {
            let streams: Vec<_> = compare::compared(&ran, opts)
                .into_iter()
                .map(|(_, old, new)| (old, new))
                .collect();
            evidence.matched(&case.name, &streams, Some(&written), generated);
        }
        // An accepted difference says nothing about the cases that match.
        printed |= ok && !(leaves_nothing(old, opts) && leaves_nothing(new, opts));
        silent.push(if ok {
            silent_failure(old, new, opts)
        } else {
            None
        });
        let fuzz = fuzzed.as_ref().filter(|_| generated).map(|f| {
            let i = index - corpus;
            let (spec, from, ops, data) = &f.cases[i];
            FuzzCase {
                from: from.clone(),
                mutations: ops.clone(),
                saved: if ok {
                    None
                } else {
                    save_finding(opts, f.seed, i, spec, data)
                },
            }
        });
        cases.push(CaseResult {
            input: case.name.clone(),
            ok,
            accepted: if ok {
                None
            } else {
                accept_for(opts, &case.name).map(|a| a.reason.clone())
            },
            problems,
            unstable: !ran.changes.is_empty(),
            first_diff,
            files: written.diffs,
            old_ms: old_time.as_secs_f64() * 1000.0,
            new_ms: new_time.as_secs_f64() * 1000.0,
            fuzz,
        });
        if opts.select.fail_fast && cases.last().is_some_and(|c| !c.ok && c.accepted.is_none()) {
            break;
        }
    }
    let ran = cases.len();
    left_out.extend(specs.iter().take(corpus).skip(ran).map(|c| c.name.clone()));
    let generated_left = specs.len() - ran.max(corpus);
    let partial = Partial::new(opts, ran, left_out, generated_left, ran < specs.len());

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
            let accepted = accept_for(opts, &c.input).map(|a| a.reason.clone());
            if let Some(problems) = quiet.filter(|_| partial.is_none() || accepted.is_some()) {
                c.ok = false;
                c.problems = problems;
                c.accepted = accepted;
            }
        }
    }

    // An accepted difference that is gone, or that names no case, is a contract out of date.
    // Nothing is known about the cases that did not run.
    let not_run: HashSet<String> = partial
        .iter()
        .flat_map(|p| p.names.iter().map(|n| clean(n)))
        .collect();
    let stale_accepts = opts
        .accept
        .iter()
        .filter(|a| !not_run.contains(&clean(&a.case)))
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
        let generated = cases.get(corpus..).unwrap_or_default();
        let failed: Vec<&CaseResult> = generated
            .iter()
            .filter(|c| !c.ok && c.accepted.is_none())
            .collect();
        FuzzSummary {
            seed: f.seed,
            requested: opts.fuzz,
            generated: f.cases.len(),
            seeds: f.seeds,
            accepted_skipped: f.accepted_skipped,
            matched: generated.iter().filter(|c| c.ok).count(),
            failed: failed.len(),
            not_run: f.cases.len() - generated.len(),
            replay: select::replay(opts.fuzz, f.seed, &opts.select.cases),
            findings: failed
                .iter()
                .any(|c| c.fuzz.as_ref().is_some_and(|z| z.saved.is_some()))
                .then(|| FINDINGS.to_string()),
        }
    });
    // Next to the corpus: the reports count generated cases from the end. A partial run says
    // nothing about what the other cases write, and never passes for a full one.
    if partial.is_none() && cases.iter().any(|c| c.ok || c.accepted.is_some()) {
        cases.splice(corpus..corpus, unwritten.iter().map(never_written));
    }
    let reported = cases.len();
    let matched = cases.iter().filter(|c| c.ok).count();
    let accepted = cases.iter().filter(|c| c.accepted.is_some()).count();
    let new_ms = new_total.as_secs_f64() * 1000.0;
    let changes = watch.changes();
    Ok(DiffReport {
        old: opts.old.clone(),
        new: opts.new.clone(),
        total: reported + partial.as_ref().map_or(0, |p| p.not_run),
        matched,
        accepted,
        failed: reported - matched - accepted,
        partial,
        nothing_compared,
        only_exit_codes: matched > 0
            && matched + accepted == reported
            && !printed
            && !nothing_compared,
        comparison: evidence.finish(),
        files: (files.compares() || summary.edited_inputs > 0).then_some(summary),
        uncompared_files: changes.files,
        changed_inputs: changes.inputs,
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
