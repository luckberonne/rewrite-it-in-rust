//! `cargo riir diff`: differential testing. Run the old and the new program on
//! the same cases and compare exit codes, stdout and (optionally) stderr.
//!
//! A case is a corpus file, or an entry of a `riir.toml` contract with its own
//! arguments, environment and stdin (see [`crate::contract`]).

mod about;
mod accept;
mod cases;
mod compare;
mod compare_as;
mod conditions;
mod console;
mod coverage;
mod env;
mod exec;
mod files;
mod findings;
mod fresh;
mod fuzz_args;
mod gaps;
mod generator;
mod groups;
mod help;
mod input;
mod known;
mod mask;
mod masked;
mod notes;
mod panics;
mod parallel;
mod process;
mod progress;
mod quiet;
mod reaper;
mod recorded;
mod report;
mod scope;
mod select;
mod show;
mod signature;
mod spelling;
mod steps;
mod suggest;
#[cfg(test)]
mod tests;
mod time;
mod tree;
mod unused;
mod watch;
mod written;

pub(crate) use accept::is_fingerprint;
pub use accept::{current_difference, pin_hint};
pub(crate) use cases::clean;
pub use cases::{FINDINGS, collect_inputs};
pub use compare::Deviation;
pub(crate) use compare::{difference, largest_deviation};
pub use compare_as::{CompareAs, CompareNotes, Format, JsonPath};
pub(crate) use compare_as::{
    Forgiven, compare_rules, file_output, forgiven, hides_all, json_rules, spots,
};
pub use conditions::{Conditions, Setting};
pub use console::print;
pub use coverage::Coverage;
pub use files::{FileRules, Ignore};
pub use findings::Shrunk;
pub use fuzz_args::check_options;
pub use gaps::unverified;
pub use generator::FuzzGenerator;
pub use groups::{Failure, FailureGroup};
pub use help::{Help, Side, run_help};
pub use known::{
    Known, KnownAs, KnownFailures, KnownList, Update, save_known, verdict as known_verdict,
};
pub use mask::Mask;
pub(crate) use masked::fully_masked;
pub use parallel::Parallel;
pub use quiet::{ExitCodeOnly, QuietMatch};
pub(crate) use recorded::same_but_line_endings;
pub use recorded::{Drift, DriftedCase, OldRecorded, Saved, drift, save_old};
pub use report::{
    ALL_BLIND, MOSTLY_EXIT_CODES, NOTHING_COMPARED, ONLY_EXIT_CODES, UNSTABLE, junit, markdown,
    skipped_seeds, speed_text,
};
pub use scope::Scope;
pub use select::{Partial, Selection, remember};
pub use suggest::SuggestedReplace;
pub use time::{SlowerCase, slower_text};
pub use unused::unused_text;
pub(crate) use written::Written;
pub use written::{FileDiff, FileProblem};

use crate::evidence::{Collector, Comparison};
use accept::Judged;
use anyhow::{Result, bail};
use cases::{build_cases, fuzz_cases};
use compare::{leaves_nothing, silent_failure};
use compare_as::Notes;
use exec::{CaseRun, quoted_placeholder, run_case};
use files::Files;
use findings::Failures;
use groups::Sizes;
use parallel::{Plan, run_ordered};
use serde::{Deserialize, Serialize};
use signature::Signature;
use std::borrow::Cow;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::Duration;
use unused::Unused;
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
    /// Instead of [`DiffOptions::timeout`].
    pub timeout: Option<Duration>,
    /// Never runs at the same time as another case: it shares something the contract can't see.
    pub serial: bool,
    /// Copied into the directory of every run of this case, instead of the one of the contract.
    pub fixture: Option<PathBuf>,
    /// Run in the directory before the program, instead of the `before` of the contract. An empty
    /// line: none.
    pub before: Option<String>,
    /// Arguments of the commands that run one after the other in the same directory, instead of
    /// `args`. Each one is compared.
    pub steps: Vec<String>,
}

/// A difference kept on purpose. It is counted apart, never hidden.
#[derive(Debug, Clone)]
pub struct Accept {
    pub case: String,
    pub reason: String,
    /// The only difference it covers, as [`CaseResult::difference`] gives it. `None`: any.
    pub difference: Option<String>,
}

#[derive(Debug, Clone)]
pub struct DiffOptions {
    /// Command for the original program. `{}` is replaced by the input path; without `{}` the input is piped to stdin.
    pub old: String,
    pub new: String,
    /// What the original answered when it was recorded, to compare with that instead of running `old`.
    pub old_recorded: Option<PathBuf>,
    /// The files the original is made of. A recording made with other ones is out of date.
    pub old_sources: Vec<PathBuf>,
    /// Corpus files or directories: one case per file.
    pub inputs: Vec<PathBuf>,
    pub cases: Vec<CaseSpec>,
    /// Variables for every case. A case's own `env` wins.
    pub env: Vec<(String, String)>,
    /// Start from the same small environment on every machine, instead of inheriting this one's.
    pub clean_env: bool,
    pub compare_stderr: bool,
    /// When stderr is not compared, don't warn that it differs: the contract says it may.
    pub ignore_stderr: bool,
    pub ignore_trailing_whitespace: bool,
    /// CRLF and LF are the same line ending. Other blanks still count.
    pub ignore_crlf: bool,
    pub timeout: Duration,
    /// The port may take this many times what the original takes, within `timeout`.
    pub timeout_factor: Option<f64>,
    /// Times each side runs on each case, to measure speed and to check that it always answers the
    /// same. The old/new comparison uses the first run.
    pub runs: usize,
    /// Applied to both outputs before comparing (a timestamp, a temp path…).
    pub replace: Vec<Mask>,
    /// What the numbered masks have counted in the case that ran (see [`DiffOptions::numbered`]).
    pub(crate) numbers: Option<std::sync::Arc<mask::Numbers>>,
    /// Numbers that differ by at most this much are equal (relative; absolute below 1).
    pub float_tolerance: Option<f64>,
    /// Outputs that are not compared byte for byte, but as JSON or in any order.
    pub compare: Vec<CompareAs>,
    pub accept: Vec<Accept>,
    /// Cases that fail for now, and don't fail the run.
    pub known: Known,
    /// Commands run here, and relative paths start here. `None`: the current directory.
    pub dir: Option<PathBuf>,
    /// Extra cases made by mutating the corpus (see [`crate::fuzz`]). 0: none.
    pub fuzz: usize,
    /// Options to combine in generated cases (`[diff.fuzz] args`), each one a list of words.
    pub fuzz_args: Vec<Vec<String>>,
    /// How to ask each program for its options (`[diff] help`), for `cargo riir options`.
    pub help: Option<Help>,
    /// A program that prints one input for the seed in `RIIR_SEED` (`[diff.fuzz] generator`).
    pub fuzz_generator: Option<String>,
    /// Seed for the mutations; `None` picks one, and the report says which.
    pub seed: Option<u64>,
    /// Cases that run at the same time. 1: one after the other, the only way to time them.
    pub jobs: usize,
    /// No two cases run at the same time, whatever `jobs` says.
    pub serial: bool,
    /// Shrink the generated inputs that fail and save one example of each failure. Otherwise every
    /// one is saved as it was generated.
    pub shrink: bool,
    /// The files the programs write, besides those in `{out}`.
    pub files: FileRules,
    /// Every run of every program starts in a new, empty directory (`cwd = "fresh"`).
    pub fresh: bool,
    /// A directory copied into each of those, which nobody modifies.
    pub fixture: Option<PathBuf>,
    /// A command that prepares the directory of each run (`git init`), not timed, the same for
    /// both programs. When it fails the case fails.
    pub before: Option<String>,
    /// The part of the contract to run.
    pub select: Selection,
    /// What the command line replaced of the contract (`inputs`, `old`, `new`).
    pub replaced: Vec<&'static str>,
}

impl Default for DiffOptions {
    fn default() -> Self {
        DiffOptions {
            old: String::new(),
            new: String::new(),
            old_recorded: None,
            old_sources: Vec::new(),
            inputs: Vec::new(),
            cases: Vec::new(),
            env: Vec::new(),
            clean_env: false,
            compare_stderr: false,
            ignore_stderr: false,
            ignore_trailing_whitespace: false,
            ignore_crlf: false,
            timeout: Duration::from_secs(10),
            timeout_factor: None,
            runs: 3,
            replace: Vec::new(),
            numbers: None,
            float_tolerance: None,
            compare: Vec::new(),
            accept: Vec::new(),
            known: Known::default(),
            dir: None,
            fuzz: 0,
            fuzz_args: Vec::new(),
            help: None,
            fuzz_generator: None,
            seed: None,
            jobs: 1,
            serial: false,
            shrink: true,
            files: FileRules::default(),
            fresh: false,
            fixture: None,
            before: None,
            select: Selection::default(),
            replaced: Vec::new(),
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
    /// Set for binary outputs, where a line means nothing: the first byte that differs, from 0.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub offset: Option<usize>,
    /// In an output read as JSON, how to get to the value: `$.items[2].name`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// Why the output was not read as the contract says.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub why: Option<String>,
    pub old: String,
    pub new: String,
}

impl FirstDiff {
    /// `line 3`, `$.items[2].name (line 14)` of a JSON output, or `byte 1042` of a binary one.
    pub fn at(&self) -> String {
        match (self.offset, &self.path) {
            (Some(offset), _) => format!("byte {offset}"),
            (None, Some(path)) => format!("{path} (line {})", self.line),
            (None, None) => format!("line {}", self.line),
        }
    }

    /// `differs at line 3`, and what else there is to know about it.
    pub(crate) fn differs(&self) -> String {
        match &self.why {
            Some(why) => format!("differs at {}: {why}", self.at()),
            None => format!("differs at {}", self.at()),
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct CaseResult {
    /// The case name: the input path for corpus files.
    pub input: String,
    /// Same exit status and output.
    pub ok: bool,
    /// Why the difference is accepted, when it is.
    pub accepted: Option<String>,
    /// Identifies how the case differs, to accept this difference and no other.
    pub difference: Option<String>,
    /// The accept entry is limited to this difference.
    pub pinned: bool,
    /// How it fails, if it does and is not accepted. Cases that fail alike share it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub failure: Option<Failure>,
    /// It fails as the list of known failures says, so it does not fail the run.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known: Option<KnownAs>,
    pub problems: Vec<String>,
    /// A program answered differently when it ran again on this same case.
    pub unstable: bool,
    /// The case matches, and neither program printed anything that is compared.
    pub only_exit_code: bool,
    pub first_diff: Option<FirstDiff>,
    /// The files that differ, among those the programs wrote.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<FileDiff>,
    /// Where stderr differs, when it is not compared. It never fails the case.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub stderr_diff: Option<FirstDiff>,
    pub old_ms: f64,
    pub new_ms: f64,
    /// Set for generated cases: where they came from and where a failing one was saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fuzz: Option<FuzzCase>,
}

impl CaseResult {
    /// It differs, and neither the contract nor the list of known failures has it.
    pub fn fails(&self) -> bool {
        !self.ok && self.accepted.is_none() && self.known.is_none()
    }

    /// Sorts failing cases by how much they add: first the corpus and one generated input of each
    /// kind, then more examples of a kind, then the ones that were not worth saving.
    pub fn novelty(&self) -> u8 {
        match &self.fuzz {
            Some(f) if f.same_as.is_some() => 1 + u8::from(f.saved.is_none()),
            _ => 0,
        }
    }

    /// The case differs, and this is what the contract says about it.
    fn fail(&mut self, problems: Vec<String>, judged: Judged) {
        self.ok = false;
        self.only_exit_code = false;
        self.problems = problems;
        self.problems.extend(
            judged
                .refused
                .map(|why| format!("the accept entry does not cover this: {why}")),
        );
        self.accepted = judged.accepted;
        self.pinned = judged.pinned;
        self.difference = judged.difference;
    }
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct FuzzCase {
    /// The corpus case it was mutated from.
    pub from: String,
    pub mutations: Vec<String>,
    /// The arguments it ran with, as a shell reads them, when the case has any: the contract case's
    /// own, and the ones made up for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<String>,
    /// What is wrong with the made-up arguments on purpose, if anything.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub invalid_args: Option<String>,
    /// Identifies the input, whatever its number: what the list of known failures calls it.
    pub input_id: String,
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
pub struct FuzzArgs {
    pub options: usize,
    /// Generated cases that got at least one option.
    pub cases: usize,
    /// Of those generated, the ones with something wrong in them on purpose.
    pub invalid: usize,
    /// Pairs of the listed options, and how many of them ran together in a case that was valid.
    pub pairs: usize,
    pub pairs_run: usize,
    /// Cases whose `{input_word}` became `{word}` because the input had no word.
    pub no_input_word: usize,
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
    /// Cases with `steps`, which `--fuzz` does not mutate or run.
    pub steps_skipped: usize,
    pub matched: usize,
    /// Matches where neither program printed anything: most often, both reject the input.
    pub only_exit_code: usize,
    /// Of those, the ones where both programs fail.
    pub both_reject: usize,
    pub failed: usize,
    /// They fail as the list of known failures says.
    pub known: usize,
    /// How many different ways of failing there are among them (see [`FuzzCase::signature`]).
    pub kinds: usize,
    /// Left out by `--fail-fast`.
    pub not_run: usize,
    /// The flags that bring these inputs back.
    pub replay: String,
    /// Where failing inputs were saved, if any failed.
    pub findings: Option<String>,
    /// Arguments made up from `[diff.fuzz] args`: the options listed, the cases that got some, and
    /// the ones where something is wrong on purpose.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<FuzzArgs>,
    /// How many inputs the generator made and how many are mutations, when there is a generator.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub generator: Option<FuzzGenerator>,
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
    /// The original did not run: this is where its answers come from.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub old_recorded: Option<OldRecorded>,
    /// Every case, also the ones that did not run.
    pub total: usize,
    pub matched: usize,
    /// Cases that differ in a way the contract accepts.
    pub accepted: usize,
    /// Cases that differ as the list of known failures says. They are no parity, and don't fail the
    /// command.
    pub known: usize,
    /// The other cases that differ. The command fails when this is not zero.
    pub failed: usize,
    /// The failing cases, put together by how they fail. The most common failure first.
    pub groups: Vec<FailureGroup>,
    /// `None`: every case ran. Otherwise the numbers above say nothing about the rest.
    pub partial: Option<Partial>,
    /// Both programs failed without output on every case that would have matched, so those cases
    /// count as failed: a wrong path or flag makes any two programs agree on nothing. A partial run
    /// only warns: the cases that show the commands work may be among the ones left out.
    pub nothing_compared: bool,
    /// Nothing failed, but no matching case printed anything: only exit codes were compared.
    pub only_exit_codes: bool,
    /// The matches, of any number of them, where only the exit code was compared.
    pub exit_code_only: ExitCodeOnly,
    /// What a match means under this contract's rules.
    pub comparison: Comparison,
    /// Set when the contract compares files, or the programs edit their inputs.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub files: Option<FilesSummary>,
    /// New or changed files where the commands ran, or next to their inputs, that nobody compared.
    pub uncompared_files: Vec<String>,
    /// Those of them that are new in a folder of inputs: a run over that folder takes them in.
    pub new_beside_inputs: Vec<String>,
    /// Inputs of other cases, or files for stdin, that a program changed: they are not put back.
    pub changed_inputs: Vec<String>,
    /// Cases whose stderr differs, when it is not compared.
    pub stderr_differs: usize,
    /// The contract says that stderr may differ (`stderr = "ignore"`).
    pub stderr_ignored: bool,
    /// Masks for what changed between two runs of a program, to consider: none is applied.
    pub suggested_replace: Vec<SuggestedReplace>,
    /// Accept entries that no longer match a difference.
    pub stale_accepts: Vec<String>,
    /// The list of known failures against this run, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub known_failures: Option<KnownFailures>,
    /// `replace` patterns that match no output: a typo hides nothing, and nobody notices.
    pub unused_replace: Vec<String>,
    /// Set when the contract has `[[diff.compare]]` entries.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub compare_notes: Option<CompareNotes>,
    pub old_total_ms: f64,
    pub new_total_ms: f64,
    /// old / new wall time. > 1 means the new program is faster.
    pub speedup: Option<f64>,
    pub speed: Option<Speed>,
    /// Cases where the port takes at least twice as long in every run, worst first. A faster total
    /// says nothing about them.
    pub slower_cases: Vec<SlowerCase>,
    pub runs: usize,
    pub cases: Vec<CaseResult>,
    /// The locale and time zone the programs saw, and what the command line replaced.
    pub conditions: Conditions,
    /// What the run had (cases, biggest input, options) and what is evidently thin.
    pub coverage: Coverage,
    /// Why there is no speed, when a claim would have no basis.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub speed_note: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fuzz: Option<FuzzSummary>,
    /// Set when `--jobs` asked for more than one: what ran together, and what that means for times.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parallel: Option<Parallel>,
}

impl DiffReport {
    /// The contract holds: every case ran, none differs, and none is known to fail.
    pub fn passed(&self) -> bool {
        let known = self.known_failures.as_ref().map_or(0, |k| k.listed);
        self.failed == 0 && self.partial.is_none() && known == 0
    }

    /// The list of known failures has entries to take out.
    pub fn list_outdated(&self) -> bool {
        self.known_failures
            .as_ref()
            .is_some_and(|k| !k.outdated.is_empty())
    }

    /// Most matches have no output behind them, only an exit code.
    pub fn mostly_exit_codes(&self) -> bool {
        self.exit_code_only.mostly(self.matched)
    }

    /// Every case that differs does so because a command can't run, not because of the port: the
    /// run says nothing about the port.
    pub fn only_setup_failures(&self) -> bool {
        let mut failing = self.cases.iter().filter(|c| c.fails()).peekable();
        failing.peek().is_some()
            && failing.all(|c| c.failure.as_ref().is_some_and(|f| f.could_not_run))
    }

    /// A failing case where a program changed its answer.
    pub fn has_unstable(&self) -> bool {
        self.cases.iter().any(|c| c.unstable && c.fails())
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

/// The command runs a container: `docker run ...`, `podman exec ...`.
pub(crate) fn starts_container(template: &str) -> bool {
    matches!(
        template.split_whitespace().next(),
        Some("docker" | "podman" | "nerdctl")
    )
}

/// A case that fails because the contract compares something that no case writes.
fn never_written(output: &files::Output<'_>) -> CaseResult {
    CaseResult {
        input: "[diff.files]".to_string(),
        ok: false,
        accepted: None,
        difference: None,
        pinned: false,
        failure: Some(Failure::of_the_run(
            "a file under comparison is never written",
        )),
        known: None,
        problems: vec![output.never_written()],
        unstable: false,
        only_exit_code: false,
        first_diff: None,
        files: Vec::new(),
        stderr_diff: None,
        old_ms: 0.0,
        new_ms: 0.0,
        fuzz: None,
    }
}

pub fn run(opts: &DiffOptions) -> Result<DiffReport> {
    let recording = recorded::open(opts)?;
    let old_recorded = recording.as_ref().map(|r| r.report(opts));
    let opts = &*recording
        .as_ref()
        .map_or(Cow::Borrowed(opts), |r| r.options(opts));
    if let Some(it) = quoted_placeholder(&opts.old).or_else(|| quoted_placeholder(&opts.new)) {
        bail!("don't put quotes around {it}: the path is already passed safely quoted");
    }
    let _interrupted = reaper::Session::start();
    let specs = build_cases(opts)?;
    if let Some(recording) = &recording {
        recording.check(opts, &specs)?;
    }
    let (mut specs, mut left_out) = select::pick(specs, opts)?;
    let corpus = specs.len();
    let fuzzed = if opts.fuzz > 0 {
        Some(fuzz_cases(opts, &specs)?)
    } else {
        None
    };
    if let Some(f) = &fuzzed {
        specs.extend(f.cases.iter().map(|c| c.0.clone()));
    }
    let plan = Plan::new(opts, &specs);
    let mut coverage = Coverage::measure(opts, &specs, specs.len() - corpus);
    let mut cases: Vec<CaseResult> = Vec::with_capacity(specs.len());
    // Per case: what to report if it turns out that no case compared anything.
    let mut silent: Vec<Option<(Vec<String>, Judged)>> = Vec::with_capacity(specs.len());
    // Per case: the original failed without output, so a difference there shows nothing either.
    let mut mute: Vec<bool> = Vec::with_capacity(specs.len());
    let mut quiet = Vec::with_capacity(specs.len());
    let mut printed = false;
    let mut masks = Vec::new();
    let files = Files::new(opts, &specs)?;
    let sizes = Sizes::of(opts, &specs);
    let watch = Watch::new(opts, &specs[..corpus]);
    let mut summary = FilesSummary::default();
    // What the contract compares and no case has written so far.
    let mut unwritten = files.outputs();
    let mut evidence = Collector::new(opts, files.compares());
    let mut unused = Unused::new(opts);
    let mut notes = Notes::new(opts);
    let (mut old_total, mut new_total) = (Duration::ZERO, Duration::ZERO);
    let runs = opts.runs.max(1);
    let mut rounds = vec![(Duration::ZERO, Duration::ZERO); runs];
    let mut timed = 0;
    let mut failures = Failures::default();
    let mut slower_cases = Vec::new();

    let seed_of = |index: usize| {
        fuzzed
            .as_ref()
            .and_then(|f| f.cases.get(index.checked_sub(corpus)?))
            .map(|c| c.1.as_str())
    };
    // Only this runs at the same time as other cases.
    let work = |index: usize| {
        let case = &specs[index];
        let own = opts.for_case(seed_of(index).unwrap_or(&case.name));
        let runs = if index >= corpus { 1 } else { runs };
        run_case(case, index, runs, &own, &files, recording.as_ref())
    };
    let mut rechecked = Vec::new();
    run_ordered(&plan, work, CaseRun::doubtful, |index, ran, again| {
        let case = &specs[index];
        // Generated cases run once: they are there to find differences, and would skew the speed
        // with odd inputs.
        let generated = index >= corpus;
        let seed = seed_of(index);
        let covered_as = seed.unwrap_or(&case.name);
        let own = opts.for_case(covered_as);
        let opts = &*own;
        if again {
            rechecked.push(case.name.clone());
        }
        let (old, new, times) = (&ran.old, &ran.new, &ran.times);
        let old_time = median(times.iter().map(|t| t.0).collect());
        let new_time = median(times.iter().map(|t| t.1).collect());
        if ran.complete && !generated && plan.alone(index) {
            timed += 1;
            old_total += old_time;
            new_total += new_time;
            rounds.truncate(times.len());
            for (total, t) in rounds.iter_mut().zip(times) {
                total.0 += t.0;
                total.1 += t.1;
            }
            if recording.is_none() && time::much_slower(times) {
                slower_cases.push(SlowerCase {
                    input: case.name.clone(),
                    old_ms: old_time.as_secs_f64() * 1000.0,
                    new_ms: new_time.as_secs_f64() * 1000.0,
                    ratio: new_time.as_secs_f64() / old_time.as_secs_f64(),
                });
            }
        }

        let written = files.judge(&ran, opts);
        summary.compared += written.compared;
        summary.cases += usize::from(written.compared > 0);
        summary.ignored += written.ignored;
        if old.files.edits_input() || new.files.edits_input() {
            summary.edited_inputs += 1;
            evidence.compares_files();
        }
        unwritten.retain(|output| !files.wrote(&[&old.files, &new.files], output));
        let (problems, first_diff) = compare::problems(&ran, &written, opts);
        let ok = problems.is_empty();
        let names = (case.name.as_str(), covered_as);
        for (stream, old, new) in compare::printed(&ran, opts) {
            unused.saw((covered_as, stream), &old);
            unused.saw((covered_as, stream), &new);
            notes.saw(names, stream, "old", &old);
            notes.saw(names, stream, "new", &new);
        }
        if unused.any_left() || !notes.idle() {
            written.each_text(|who, file, text| {
                unused.saw((covered_as, &file_output(&file.show())), text);
                if opts.files.ignored(file, false).is_none() {
                    notes.saw(names, &file_output(&file.show()), who, text);
                }
            });
        }
        if ok {
            let shown = compare::printed(&ran, opts);
            let streams: Vec<(&[u8], &[u8])> = shown
                .iter()
                .map(|(_, old, new)| (&old[..], &new[..]))
                .collect();
            evidence.matched(&case.name, &streams, Some(&written), seed);
        }
        // An accepted difference says nothing about the cases that match.
        printed |= ok && !(leaves_nothing(old, opts) && leaves_nothing(new, opts));
        quiet.push(if ok {
            quiet::look(&case.name, old, new, opts)
        } else {
            None
        });
        let fuzz = fuzzed.as_ref().filter(|_| generated).map(|f| {
            let (_, from, ops, data) = &f.cases[index - corpus];
            FuzzCase {
                from: from.clone(),
                mutations: ops.clone(),
                args: f.shown_args(index - corpus, None),
                invalid_args: f.invalid_args(index - corpus),
                input_id: known::input_id(case, data),
                ..FuzzCase::default()
            }
        });
        // A match on nothing may turn out to be a difference: see `nothing_compared`.
        let nothing = if ok {
            silent_failure(old, new, opts)
        } else {
            None
        };
        mute.push(old.code != Some(0) && leaves_nothing(old, opts));
        let judged = if ok && nothing.is_none() {
            Judged::default()
        } else {
            accept::judge(&case.name, &ran, &written, opts)
        };
        let failure = Failure::of(&ran, &written, opts).filter(|_| judged.accepted.is_none());
        let id = fuzz.as_ref().map(|f| f.input_id.as_str());
        let known = failure.as_ref().and_then(|failure| {
            let name = clean(&case.name);
            opts.known.covers(id.unwrap_or(&name), failure)
        });
        if let Some(f) = fuzzed.as_ref().filter(|_| generated)
            && judged.accepted.is_none()
            && known.is_none()
            && let Some(signature) = Signature::of(&ran, &written, opts)
        {
            let failure = findings::Failure {
                i: index - corpus,
                signature,
                took: (old_time, new_time),
            };
            failures.add(opts, f, failure);
        }
        let stderr_diff = compare::stderr_left_out(&ran, opts);
        if judged.accepted.is_none() {
            masks.extend(ran.masks.iter().cloned());
        }
        let mut result = CaseResult {
            input: case.name.clone(),
            ok: true,
            accepted: None,
            difference: None,
            pinned: false,
            failure,
            known,
            problems,
            unstable: !ran.changes.is_empty(),
            only_exit_code: quiet.last().is_some_and(Option::is_some),
            first_diff,
            files: written.diffs,
            stderr_diff,
            old_ms: old_time.as_secs_f64() * 1000.0,
            new_ms: new_time.as_secs_f64() * 1000.0,
            fuzz,
        };
        if !ok {
            let problems = std::mem::take(&mut result.problems);
            result.fail(problems, judged);
            silent.push(None);
        } else {
            silent.push(nothing.map(|problems| (problems, judged)));
        }
        cases.push(result);
        !(opts.select.fail_fast && cases.last().is_some_and(CaseResult::fails))
    });
    let ran = cases.len();
    left_out.extend(specs.iter().take(corpus).skip(ran).map(|c| c.name.clone()));
    let generated_left = specs.len() - ran.max(corpus);
    let partial = Partial::new(opts, ran, left_out, generated_left, ran < specs.len());

    if let Some(f) = &fuzzed {
        failures.settle(opts, f, cases.get_mut(corpus..).unwrap_or_default());
    }

    // Nothing failed, and nothing was compared either: not one match has an output behind it.
    let nothing_compared = cases.iter().any(|c| c.ok)
        && cases
            .iter()
            .zip(silent.iter().zip(&mute))
            .all(|(c, (quiet, mute))| {
                if c.ok {
                    quiet.is_some()
                } else {
                    c.accepted.is_some() || *mute && opts.known.lets_pass(c)
                }
            });
    if nothing_compared {
        for (c, quiet) in cases.iter_mut().zip(silent) {
            // An entry that covers a match on nothing holds in a partial run too.
            let keep = |(_, judged): &(Vec<String>, Judged)| {
                partial.is_none() || judged.accepted.is_some()
            };
            if let Some((problems, judged)) = quiet.filter(keep) {
                c.fail(problems, judged);
                c.failure = Some(Failure::of_the_run("both programs fail without output"));
            }
        }
    }
    groups::name_failures(&mut cases);
    let known_failures =
        known::settle(opts, &mut cases, partial.as_ref(), nothing_compared, &sizes);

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
        let rejected = ExitCodeOnly::count(generated, quiet.get(corpus..).unwrap_or_default());
        let failed: Vec<&CaseResult> = generated.iter().filter(|c| c.fails()).collect();
        FuzzSummary {
            seed: f.seed,
            requested: opts.fuzz,
            generated: f.cases.len(),
            seeds: f.seeds,
            accepted_skipped: f.accepted_skipped,
            steps_skipped: f.steps_skipped,
            matched: generated.iter().filter(|c| c.ok).count(),
            only_exit_code: rejected.matches,
            both_reject: rejected.both_fail,
            failed: failed.len(),
            known: generated.iter().filter(|c| c.known.is_some()).count(),
            kinds: failed
                .iter()
                .filter_map(|c| c.fuzz.as_ref())
                .filter(|z| z.signature.is_some() && z.same_as.is_none())
                .count(),
            not_run: f.cases.len() - generated.len(),
            replay: select::replay(opts.fuzz, f.seed, &opts.select.cases),
            findings: failed
                .iter()
                .any(|c| c.fuzz.as_ref().is_some_and(|z| z.saved.is_some()))
                .then(|| FINDINGS.to_string()),
            args: f.args_summary(opts),
            generator: f.generator.clone(),
        }
    });
    // In a partial run, the output a pattern is for may be one that was not printed.
    let unused_replace = match partial {
        Some(_) => Vec::new(),
        None => unused.finish(),
    };
    let compare_notes = notes.finish(partial.is_some());
    // Case by case, so before the next step adds any.
    let exit_code_only = ExitCodeOnly::count(&cases, &quiet);
    // Next to the corpus: the reports count generated cases from the end. A partial run says
    // nothing about what the other cases write, and never passes for a full one.
    if partial.is_none() && cases.iter().any(|c| !c.fails()) {
        cases.splice(corpus..corpus, unwritten.iter().map(never_written));
    }
    let reported = cases.len();
    let matched = cases.iter().filter(|c| c.ok).count();
    if matched == 0 {
        slower_cases.clear();
    }
    slower_cases.sort_by(|a, b| b.ratio.total_cmp(&a.ratio));
    let accepted = cases.iter().filter(|c| c.accepted.is_some()).count();
    let known = cases.iter().filter(|c| c.known.is_some()).count();
    let groups = groups::collect(&cases, &sizes, CaseResult::fails);
    let new_ms = new_total.as_secs_f64() * 1000.0;
    let changes = watch.changes();
    let failed_count = reported - matched - accepted - known;
    let partial_is_none = partial.is_none();
    // Speed means nothing if not a single output matches, or if the original did not run. Nor
    // when a command can't run: its time is that of failing, and the other programs' of a
    // container starting is not the program's.
    let broken_run = cases
        .iter()
        .any(|c| c.fails() && c.failure.as_ref().is_some_and(|f| f.could_not_run));
    let container = starts_container(&opts.old) || starts_container(&opts.new);
    let has_speed = matched > 0 && new_ms > 0.0 && recording.is_none() && !broken_run && !container;
    let speed_note = (container && matched > 0 && recording.is_none()).then(|| {
        "no speed: a command starts a container, and its start-up is most of the time. Time the program inside it.".to_string()
    });
    coverage.finish(opts, ran, failed_count == 0 && partial_is_none);
    Ok(DiffReport {
        old: opts.old.clone(),
        new: opts.new.clone(),
        old_recorded,
        total: reported + partial.as_ref().map_or(0, |p| p.not_run),
        matched,
        accepted,
        known,
        failed: reported - matched - accepted - known,
        groups,
        partial,
        nothing_compared,
        only_exit_codes: matched > 0
            && matched + accepted + known == reported
            && !printed
            && !nothing_compared,
        exit_code_only,
        comparison: evidence.finish(),
        files: (files.compares() || summary.edited_inputs > 0).then_some(summary),
        uncompared_files: changes.files,
        new_beside_inputs: changes.new_beside_inputs,
        changed_inputs: changes.inputs,
        stderr_differs: cases.iter().filter(|c| c.stderr_diff.is_some()).count(),
        stderr_ignored: opts.ignore_stderr && !opts.compare_stderr,
        suggested_replace: suggest::collect(masks),
        stale_accepts,
        known_failures,
        unused_replace,
        compare_notes,
        old_total_ms: old_total.as_secs_f64() * 1000.0,
        new_total_ms: new_ms,
        speedup: has_speed.then(|| old_total.as_secs_f64() * 1000.0 / new_ms),
        speed: has_speed.then(|| judge(&rounds, timed)),
        slower_cases,
        runs: rounds.len(),
        cases,
        conditions: Conditions::of(opts),
        coverage,
        speed_note,
        fuzz,
        parallel: (opts.jobs > 1).then(|| Parallel::of(&plan, &specs, rechecked, timed)),
    })
}
