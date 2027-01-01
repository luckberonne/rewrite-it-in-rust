//! What a run is asked to do: the cases, the contract's `accept` entries and every option.

use super::*;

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
    /// Variables that this case runs without, wherever they come from.
    pub unset: Vec<String>,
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
    /// The names of the only cases to mutate (`clean`). `None`: every one that can be.
    pub(crate) fuzz_from: Option<std::collections::BTreeSet<String>>,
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
    /// Texts of a stderr that `--self-check` is not to take for the original dying.
    pub(crate) expected_crashes: Vec<String>,
    /// Both sides are the original, and `--self-check` reads what else it says.
    pub(crate) self_check: bool,
    /// Ways of breaking the output to try at the end (`broken_output`).
    pub broken_output: Vec<Broken>,
    /// The programs write there, and not to us: for that trial.
    pub(crate) stdout: Option<Broken>,
    /// What the command line replaced of the contract (`inputs`, `old`, `new`, and the rules it
    /// loosened).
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
            expected_crashes: Vec::new(),
            self_check: false,
            broken_output: Vec::new(),
            stdout: None,
            fuzz: 0,
            fuzz_args: Vec::new(),
            fuzz_from: None,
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
