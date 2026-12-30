//! What to do with the generated inputs that fail: shrink them, and keep one example of each failure.
//!
//! One bug can break most mutants of a corpus. Failures are put together by their [`Signature`], and
//! the smallest input of each kind is shrunk and saved. Two bugs can share a signature, so more
//! inputs of the same kind are shrunk while there is time: ending in the same few bytes, they add
//! nothing; ending somewhere else, they are saved too.

use super::cases::{Fuzzed, finding_path, replay_path, save_finding};
use super::compare;
use super::exec::{CaseRun, at, run_case};
use super::files::Files;
use super::fuzz_args::fewest;
use super::input::Original;
use super::progress::{Progress, shown};
use super::signature::{Ending, Signature};
use super::time::{self, Limit};
use super::traceback;
use super::{CaseResult, CaseSpec, DiffOptions, FirstDiff, FuzzCase};
use crate::shrink::{self, Stop};
use serde::Serialize;
use std::time::{Duration, Instant};

/// Candidates tried per input. Most need one or two hundred.
const MAX_RUNS: usize = 500;

/// For all the shrinking of a run. Results don't depend on it unless programs are slow.
const MAX_TIME: Duration = Duration::from_secs(60);

/// Different examples saved per kind of failure, out of this many inputs shrunk.
const EXAMPLES: usize = 3;
const LOOKS: usize = 5;

/// Candidates tried in all looking for second examples.
const MORE_RUNS: usize = 500;

/// Shortest timeout while shrinking. A candidate that hangs must not cost ten seconds.
const MIN_TIMEOUT: Duration = Duration::from_millis(500);

/// A smaller input that fails like the generated one.
#[derive(Debug, Clone, Serialize)]
pub struct Shrunk {
    pub from_bytes: usize,
    pub to_bytes: usize,
    /// Times both programs ran to find it.
    pub runs: usize,
    /// Which limit stopped it, if something smaller may exist: `runs` or `time`.
    pub stopped: Option<&'static str>,
    /// The input itself, escaped, when it is short.
    pub input: Option<String>,
    /// The arguments that remain, when made-up ones were part of the failure: the fewest that
    /// still fail like this.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<String>,
    /// How many groups of made-up arguments there were, and how many are left.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options_from: Option<usize>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub options_to: Option<usize>,
    /// How the programs differ on it.
    pub problems: Vec<String>,
    pub first_diff: Option<FirstDiff>,
}

/// A generated case that failed.
pub(super) struct Failure {
    /// Its index among the generated ones.
    pub(super) i: usize,
    pub(super) signature: Signature,
    /// How long each program took.
    pub(super) took: (Duration, Duration),
}

/// The generated cases that failed so far.
#[derive(Default)]
pub(super) struct Failures {
    all: Vec<Failure>,
    /// The first of each kind, saved as soon as it failed: the rest of the inputs can take an hour,
    /// and the user can stop waiting. Only the ones that were not on disk before.
    early: Vec<usize>,
}

impl Failures {
    /// `wait`: a program has not run so far, so whether this is worth keeping is known at the end.
    pub(super) fn add(
        &mut self,
        opts: &DiffOptions,
        fuzzed: &Fuzzed,
        failure: Failure,
        wait: bool,
    ) {
        let is_new = !self.all.iter().any(|f| same_kind(fuzzed, f, &failure));
        // Without shrinking, every one is kept as it is.
        if (is_new || !opts.shrink) && !wait {
            let i = failure.i;
            let path = finding_path(fuzzed.seed, i, &fuzzed.cases[i].0);
            let known = at(opts.dir.as_deref(), &path).exists();
            save(opts, fuzzed, i, None, &fuzzed.cases[i].3);
            if !known {
                self.early.push(i);
            }
        }
        self.all.push(failure);
    }

    /// Shrink and save the failing inputs, and note in `cases` (the generated ones) what became of
    /// them.
    pub(super) fn settle(
        self,
        opts: &DiffOptions,
        fuzzed: &Fuzzed,
        cases: &mut [CaseResult],
        keep: bool,
    ) {
        settle(opts, fuzzed, &self.all, cases, keep);
        // A smaller input of the same kind took the place of these.
        for i in self.early {
            if cases[i].fuzz.as_ref().is_some_and(|f| f.saved.is_none()) {
                let path = finding_path(fuzzed.seed, i, &fuzzed.cases[i].0);
                let _ = std::fs::remove_file(at(opts.dir.as_deref(), &replay_path(&path)));
                let _ = std::fs::remove_file(at(opts.dir.as_deref(), &path));
            }
        }
    }
}

fn settle(
    opts: &DiffOptions,
    fuzzed: &Fuzzed,
    failures: &[Failure],
    cases: &mut [CaseResult],
    keep: bool,
) {
    let kinds = by_kind(fuzzed, failures);
    for kind in &kinds {
        for (n, failure) in kind.iter().enumerate() {
            let same_as = (n > 0).then(|| fuzzed.cases[kind[0].i].0.name.clone());
            if let Some(fuzz) = &mut cases[failure.i].fuzz {
                fuzz.signature = Some(failure.signature.to_string());
                fuzz.same_as = same_as;
            }
        }
    }
    if !keep {
        return;
    }
    if !opts.shrink {
        for failure in failures {
            let saved = save(opts, fuzzed, failure.i, None, &fuzzed.cases[failure.i].3);
            note(cases, failure.i, |fuzz| fuzz.saved = saved);
        }
        return;
    }
    let mut lab = Lab {
        opts,
        fuzzed,
        deadline: Instant::now() + MAX_TIME,
        more_runs: MORE_RUNS,
        progress: Progress::new(),
    };
    // One example of every kind first.
    let mut found: Vec<Vec<Example>> = kinds
        .iter()
        .map(|kind| vec![lab.first_example(kind[0], cases)])
        .collect();
    // Then others of each kind, small and large: what they were made from may matter.
    for look in 1..LOOKS {
        for (kind, found) in kinds.iter().zip(&mut found) {
            let at = look * (kind.len() - 1) / (LOOKS - 1);
            let before = (look - 1) * (kind.len() - 1) / (LOOKS - 1);
            if at > before
                && found.len() < EXAMPLES
                && lab.more_runs > 0
                && let Some(another) = lab.another_example(kind[at], found, cases)
            {
                found.push(another);
            }
        }
    }
    lab.progress.clear();
}

/// Two inputs fail alike. A contract case with its own arguments is a kind apart: the same
/// difference under another option is worth its own example.
fn same_kind(fuzzed: &Fuzzed, a: &Failure, b: &Failure) -> bool {
    let context = |f: &Failure| {
        let (args, env) = fuzzed.own(f.i);
        (args, env, fuzzed.cases[f.i].0.input.is_some())
    };
    a.signature == b.signature && context(a) == context(b)
}

/// The failures of each kind, the smallest input first.
fn by_kind<'a>(fuzzed: &Fuzzed, failures: &'a [Failure]) -> Vec<Vec<&'a Failure>> {
    let mut kinds: Vec<Vec<&Failure>> = Vec::new();
    for failure in failures {
        let same = kinds.iter_mut().find(|k| same_kind(fuzzed, k[0], failure));
        match same {
            Some(kind) => kind.push(failure),
            None => kinds.push(vec![failure]),
        }
    }
    for kind in &mut kinds {
        kind.sort_by_key(|f| (fuzzed.cases[f.i].3.len(), f.i));
    }
    kinds
}

/// Keep an input with the made-up arguments that `keep` leaves in (`None`: all of them).
fn save(
    opts: &DiffOptions,
    fuzzed: &Fuzzed,
    i: usize,
    keep: Option<&[bool]>,
    data: &[u8],
) -> Option<String> {
    let (args, env) = fuzzed.replay(i, keep);
    save_finding(
        opts,
        fuzzed.seed,
        i,
        &fuzzed.cases[i].0,
        data,
        (&args, &env),
    )
}

/// Save the shortest generated input that crashed the original, so that it can be run again. A
/// crash that fails the self-check goes before one it only mentions.
pub(super) fn keep_crash(opts: &DiffOptions, fuzzed: &Fuzzed, cases: &mut [CaseResult]) {
    let worst = cases
        .iter()
        .enumerate()
        .filter_map(|(i, c)| {
            let crash = c.crash.as_ref().filter(|crash| !crash.expected)?;
            Some((i, !crash.compared))
        })
        .min_by_key(|(i, mentioned)| (*mentioned, fuzzed.cases[*i].3.len()));
    let Some((i, _)) = worst else {
        return;
    };
    let Some(saved) = save(opts, fuzzed, i, None, &fuzzed.cases[i].3) else {
        return;
    };
    let mut spec = fuzzed.cases[i].0.clone();
    spec.args = fuzzed.replay(i, None).0;
    let file = Some(std::path::PathBuf::from(saved));
    if spec.stdin.is_some() {
        spec.stdin = file;
    } else {
        spec.input = file;
    }
    if let Some(crash) = &mut cases[i].crash {
        crash.replay = Some(traceback::replay_line(&opts.old, &spec));
    }
}

/// Inputs that took both programs over a limit that are kept: a few are enough to look into.
const LIMITED: usize = 5;

/// Keep generated inputs on which both programs hit the same limit. Nothing was compared there,
/// and what is behind it, such as a path that takes quadratic time, can't be looked into without
/// the input.
pub(super) fn keep_limited(opts: &DiffOptions, fuzzed: &Fuzzed, cases: &mut [CaseResult]) {
    let limited = cases
        .iter_mut()
        .enumerate()
        .filter(|(_, c)| c.limit.is_some());
    for (i, case) in limited.take(LIMITED) {
        let saved = save(opts, fuzzed, i, None, &fuzzed.cases[i].3);
        if let Some(fuzz) = &mut case.fuzz {
            fuzz.saved = saved;
        }
    }
}

fn note(cases: &mut [CaseResult], i: usize, change: impl FnOnce(&mut FuzzCase)) {
    if let Some(fuzz) = &mut cases[i].fuzz {
        change(fuzz);
    }
}

/// Why an input is saved as it was generated.
enum Unshrunk {
    /// The same input gave another result when it ran again. Has the changes seen between two runs
    /// in a row, if any, and whether a longer timeout may settle it.
    Unstable(Vec<String>, bool),
    /// It is the setup, not the input.
    Setup,
    NoTime,
}

/// A failing input with the made-up arguments that stay with it.
#[derive(Clone)]
struct Example {
    data: Vec<u8>,
    keep: Vec<bool>,
    /// What `keep` comes to: two examples are the same when they run the same arguments.
    args: String,
}

/// Runs both programs on candidates.
struct Lab<'a> {
    opts: &'a DiffOptions,
    fuzzed: &'a Fuzzed,
    deadline: Instant,
    /// What is left of [`MORE_RUNS`].
    more_runs: usize,
    progress: Progress,
}

impl Lab<'_> {
    /// Shrink and save the first example of a kind. Whatever happens, something is saved.
    fn first_example(&mut self, failure: &Failure, cases: &mut [CaseResult]) -> Example {
        let i = failure.i;
        let generated = &self.fuzzed.cases[i].3;
        // Now, and again whenever it gets smaller: nothing is lost if the user stops waiting.
        let whole = Example {
            data: generated.clone(),
            keep: self.fuzzed.all(i),
            args: self.fuzzed.replay(i, None).0,
        };
        save(self.opts, self.fuzzed, i, Some(&whole.keep), generated);
        let (best, shrunk, why) = match self.shrink(failure, true) {
            Ok((best, shrunk)) => (best, Some(shrunk), None),
            Err(Unshrunk::Setup) => (whole, None, None),
            Err(Unshrunk::NoTime) => {
                let why = format!("the {} s for shrinking ran out", MAX_TIME.as_secs());
                (whole, None, Some(why))
            }
            Err(Unshrunk::Unstable(changes, _)) => {
                // With --runs 1 the user said that the programs keep state.
                if self.opts.runs > 1 {
                    cases[i].unstable = true;
                    cases[i].problems.extend(changes);
                }
                let why = "it failed in another way, or not at all, when it ran again";
                (whole, None, Some(why.to_string()))
            }
        };
        let saved = save(self.opts, self.fuzzed, i, Some(&best.keep), &best.data);
        note(cases, i, |fuzz| {
            fuzz.saved = saved;
            fuzz.shrunk = shrunk;
            fuzz.not_shrunk = why;
        });
        best
    }

    /// Shrink another input of the same kind. `None` if it leads to the same place, or nowhere.
    fn another_example(
        &mut self,
        failure: &Failure,
        found: &[Example],
        cases: &mut [CaseResult],
    ) -> Option<Example> {
        let shrunk = self.shrink(failure, false).ok();
        let runs = shrunk.as_ref().map_or(1, |(_, s)| s.runs);
        self.more_runs = self.more_runs.saturating_sub(runs);
        let (best, shrunk) = shrunk?;
        if shrunk.stopped.is_some()
            || found
                .iter()
                .any(|f| (&f.data, &f.args) == (&best.data, &best.args))
        {
            return None;
        }
        let saved = save(
            self.opts,
            self.fuzzed,
            failure.i,
            Some(&best.keep),
            &best.data,
        );
        note(cases, failure.i, |fuzz| {
            fuzz.saved = saved;
            fuzz.shrunk = Some(shrunk);
        });
        Some(best)
    }

    fn shrink(
        &mut self,
        failure: &Failure,
        keep_best: bool,
    ) -> Result<(Example, Shrunk), Unshrunk> {
        if failure.signature.is_setup_problem() {
            return Err(Unshrunk::Setup);
        }
        let now = Instant::now();
        // Half of what is left at most, so that one slow kind doesn't use up everybody's time.
        let deadline = now + self.deadline.saturating_duration_since(now) / 2;
        let full = full_timeout(&self.fuzzed.cases[failure.i].0, self.opts);
        let mut timeout = first_timeout(failure).min(full);
        loop {
            if self.deadline.saturating_duration_since(Instant::now()) < Duration::from_secs(1) {
                return Err(Unshrunk::NoTime);
            }
            match self.shrink_within(failure, timeout, deadline, keep_best) {
                Err(Unshrunk::Unstable(_, true)) if timeout < full => {
                    timeout = (timeout * 4).min(full);
                }
                result => return result,
            }
        }
    }

    fn shrink_within(
        &mut self,
        failure: &Failure,
        timeout: Duration,
        deadline: Instant,
        keep_best: bool,
    ) -> Result<(Example, Shrunk), Unshrunk> {
        let i = failure.i;
        let (case, from, _, generated) = &self.fuzzed.cases[i];
        let own = self.opts.for_case(from);
        let wanted = &failure.signature;
        let trusted = timeout == full_timeout(case, self.opts);
        let (mut hasty, mut hasty_case) = (own.clone().into_owned(), case.clone());
        if !trusted {
            hasty.timeout = timeout;
            hasty.timeout_factor = None;
            hasty_case.timeout = None;
        }
        put(self.opts, case, generated);
        let (again, how, _) = run_alone(&hasty_case, 2, &hasty)?;
        if !again.changes.is_empty() || how.as_ref() != Some(wanted) {
            let slow = wanted.has_timeout()
                || again.old.timed_out.is_some()
                || again.new.timed_out.is_some();
            return Err(Unshrunk::Unstable(again.changes, slow));
        }

        // The fewest made-up arguments first: the input is then shrunk under those alone.
        let all = self.fuzzed.all(i);
        let variant = |keep: &[bool]| {
            let mut variant = self.fuzzed.with(i, keep);
            if !trusted {
                variant.timeout = None;
            }
            variant
        };
        let (keep, tried) = fewest(all.len(), MAX_RUNS, Some(deadline), &mut |keep| {
            fails_like(wanted, &variant(keep), &hasty)
        });
        hasty_case = variant(&keep);
        let case = self.fuzzed.with(i, &keep);
        // A hang found with a short timeout is not a hang yet.
        let trusted = trusted || !wanted.has_timeout();
        let limits = shrink::Limits {
            runs: MAX_RUNS.saturating_sub(tried),
            deadline: Some(deadline),
        };
        self.progress.start(&case.name, generated.len());
        let result = shrink::shrink(generated, limits, &mut |candidate| {
            let fails = put(self.opts, &case, candidate) && fails_like(wanted, &hasty_case, &hasty);
            if fails && keep_best && trusted {
                save(self.opts, self.fuzzed, i, Some(&keep), candidate);
            }
            self.progress.step(fails.then_some(candidate.len()));
            fails
        });

        put(self.opts, &case, &result.data);
        let (_, how, (problems, first_diff)) = run_alone(&case, 1, &own)?;
        if how.as_ref() != Some(wanted) {
            return Err(Unshrunk::Unstable(Vec::new(), wanted.has_timeout()));
        }
        let shrunk = Shrunk {
            from_bytes: generated.len(),
            to_bytes: result.data.len(),
            runs: result.runs + tried,
            stopped: result.stopped.map(|s| match s {
                Stop::Runs => "runs",
                Stop::Time => "time",
            }),
            input: shown(&result.data),
            args: self.fuzzed.sets[i]
                .is_some()
                .then(|| self.fuzzed.replay(i, Some(&keep)).0),
            options_from: self.fuzzed.sets[i].as_ref().map(|_| all.len()),
            options_to: self.fuzzed.sets[i]
                .as_ref()
                .map(|_| keep.iter().filter(|k| **k).count()),
            problems,
            first_diff,
        };
        let best = Example {
            data: result.data,
            args: self.fuzzed.replay(i, Some(&keep)).0,
            keep,
        };
        Ok((best, shrunk))
    }
}

fn full_timeout(case: &CaseSpec, opts: &DiffOptions) -> Duration {
    case.timeout.unwrap_or(opts.timeout)
}

/// Ten times what the case takes when nothing hangs. A program that hangs shows it long before the
/// user's timeout. The result is checked with that one: if the program was only slow, the search
/// starts again with more patience.
fn first_timeout(failure: &Failure) -> Duration {
    let (old, new) = failure.took;
    let usual = |took: Duration, ending: &Ending| match ending {
        forever if forever.takes_forever() => Duration::ZERO,
        _ => took,
    };
    let longest =
        usual(old, failure.signature.old_ending()).max(usual(new, failure.signature.new_ending()));
    (longest * 10).max(MIN_TIMEOUT)
}

/// Where the programs read the generated input of a case. Always the same path: it may be part of
/// the output.
fn put(opts: &DiffOptions, case: &CaseSpec, data: &[u8]) -> bool {
    let path = case.input.as_ref().or(case.stdin.as_ref());
    path.is_some_and(|p| std::fs::write(at(opts.dir.as_deref(), p), data).is_ok())
}

type Differences = (Vec<String>, Option<FirstDiff>);

/// Run a case with its own places for the files it writes, which go away at once: a search runs
/// hundreds of candidates.
fn run_alone(
    case: &CaseSpec,
    runs: usize,
    opts: &DiffOptions,
) -> Result<(CaseRun, Option<Signature>, Differences), Unshrunk> {
    let files = Files::new(opts, std::slice::from_ref(case)).map_err(|_| Unshrunk::Setup)?;
    // A recording has no generated inputs, so `--fuzz` never comes with one.
    let ran = run_case(case, 0, runs, opts, &files, None);
    let written = files.judge(&ran, opts);
    let how = Signature::of(&ran, &written, opts);
    let differences = compare::problems(&ran, &written, opts);
    drop(written);
    Ok((ran, how, differences))
}

/// Both programs do what `wanted` says. The one more likely to give a quick no goes first: the port,
/// unless it is the one that hangs, or its limit depends on the time of the original.
fn fails_like(wanted: &Signature, case: &CaseSpec, opts: &DiffOptions) -> bool {
    let Ok(files) = Files::new(opts, std::slice::from_ref(case)) else {
        return false;
    };
    let input = case.input.as_ref();
    let original = input.and_then(|i| Original::read(i, at(opts.dir.as_deref(), i)).ok());
    let run = |who: &str, limit: Limit, ending: &Ending| {
        let command = if who == "old" { &opts.old } else { &opts.new };
        let run = files.run(who, command, case, 0, limit, original.as_ref());
        (Ending::of(&run) == *ending).then_some(run)
    };
    let mut limits = time::Limits::new(case, opts);
    let old_first = wanted.new_ending().takes_forever() || limits.factor.is_some();
    let both = if old_first {
        run("old", limits.original(), wanted.old_ending()).and_then(|old| {
            limits.original_took(old.elapsed);
            Some((old, run("new", limits.port(), wanted.new_ending())?))
        })
    } else {
        run("new", limits.port(), wanted.new_ending()).and_then(|new| {
            let old = run("old", limits.original(), wanted.old_ending())?;
            Some((old, new))
        })
    };
    both.is_some_and(|(old, new)| {
        let run = CaseRun {
            old,
            new,
            times: Vec::new(),
            complete: true,
            changes: Vec::new(),
            masks: Vec::new(),
            // Generated cases have an input, and a case with steps has none.
            steps: Vec::new(),
        };
        Signature::of(&run, &files.judge(&run, opts), opts).as_ref() == Some(wanted)
    })
}
