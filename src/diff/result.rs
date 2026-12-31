//! What a run reports: one result per case, the fuzz and file summaries, and the report.

use super::*;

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
    /// Both programs went over the same limit (`timeout`, or too much output): nothing was
    /// compared, so the case is neither a match nor a difference.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit: Option<String>,
    /// The arguments of a case with a `limit`, to run it again by hand.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub limit_args: Option<String>,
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
    /// What differs, in stdout or stderr, is only the name the program was called by.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by_name: Option<NameOnly>,
    pub old_ms: f64,
    pub new_ms: f64,
    /// Set for generated cases: where they came from and where a failing one was saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fuzz: Option<FuzzCase>,
    /// How the original died on it, if it did: only `--self-check` reads it.
    #[serde(skip)]
    pub(super) crash: Option<super::traceback::Crash>,
    /// The path of the original's file that its output holds, for `--self-check`.
    #[serde(skip)]
    pub(super) own_path: Option<String>,
    /// The file that a warning of the original's interpreter names, for `--self-check`.
    #[serde(skip)]
    pub(super) warned: Option<String>,
}

impl CaseResult {
    /// It differs, and neither the contract nor the list of known failures has it.
    pub fn fails(&self) -> bool {
        !self.ok && self.accepted.is_none() && self.known.is_none() && !self.limited()
    }

    /// Sorts failing cases by how much they add: first the corpus and one generated input of each
    /// kind, then more examples of a kind, then the ones that were not worth saving.
    pub fn novelty(&self) -> u8 {
        match &self.fuzz {
            Some(f) if f.same_as.is_some() => 1 + u8::from(f.saved.is_none()),
            _ => 0,
        }
    }

    /// One that is no case of the contract: something the run found in the end.
    pub(super) fn failing(input: String, problems: Vec<String>) -> Self {
        CaseResult {
            input,
            ok: false,
            accepted: None,
            difference: None,
            pinned: false,
            failure: None,
            known: None,
            limit: None,
            limit_args: None,
            problems,
            unstable: false,
            only_exit_code: false,
            first_diff: None,
            files: Vec::new(),
            stderr_diff: None,
            by_name: None,
            old_ms: 0.0,
            new_ms: 0.0,
            fuzz: None,
            crash: None,
            own_path: None,
            warned: None,
        }
    }

    /// The case differs, and this is what the contract says about it.
    pub(super) fn fail(&mut self, problems: Vec<String>, judged: Judged) {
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
    /// Generated cases where both programs hit the same limit: not compared, and not the port's fault.
    pub limited: usize,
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
    /// Cases where both programs went over the same limit. Nothing was compared in them: they are
    /// no match, and no difference of the port. A run that has some is not parity.
    pub limited: usize,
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
    /// Cases where what differs is only the name the program was called by, with the mask for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub by_name: Option<ByName>,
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
    /// The programs that could not run in any case that ran: nothing was compared.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub never_ran: Vec<NeverRan>,
    /// What the port does when its output goes nowhere, when `broken_output` asks for it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub broken_output: Option<BrokenOutput>,
    /// Set when `--jobs` asked for more than one: what ran together, and what that means for times.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub parallel: Option<Parallel>,
}

impl DiffReport {
    /// The contract holds: every case ran, none differs, and none is known to fail.
    pub fn passed(&self) -> bool {
        let known = self.known_failures.as_ref().map_or(0, |k| k.listed);
        self.failed == 0 && self.partial.is_none() && known == 0 && self.limited == 0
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
