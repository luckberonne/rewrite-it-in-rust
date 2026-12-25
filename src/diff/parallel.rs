//! Running cases at the same time, and handing their results back in the order of the contract.
//!
//! Only the running of the programs is concurrent. Judging a result, the report, the history and
//! the shrinking happen on one thread, case after case, so they can't depend on who finished first.
//! A case that could disturb another one runs apart from it, and a case that timed out or answered
//! differently while others were running is run again alone before anybody blames the port.

use super::exec::at;
use super::{CaseSpec, DiffOptions};
use shared::{Shared as SharedFiles, one_name_each, real};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

/// With whom a case may run.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Lane {
    /// With nobody: the contract says so, or says something that makes it impossible to tell.
    Alone,
    /// With any case that does not use one of these files.
    Files(Vec<PathBuf>),
}

impl Lane {
    fn clashes(&self, other: &Lane) -> bool {
        match (self, other) {
            (Lane::Files(a), Lane::Files(b)) => a.iter().any(|path| b.contains(path)),
            _ => true,
        }
    }
}

/// Which cases may run together, decided from the contract alone.
pub(super) struct Plan {
    pub(super) lanes: Vec<Lane>,
    /// Why some cases (or all) run alone, for the report.
    pub(super) notes: Vec<String>,
    /// The threads that run cases.
    pub(super) jobs: usize,
    /// The files that cases share while they run together: not in their lanes.
    pub(super) shared: SharedFiles,
}

impl Plan {
    pub(super) fn new(opts: &DiffOptions, specs: &[CaseSpec]) -> Self {
        let mut notes = Vec::new();
        let mut jobs = opts.jobs.max(1);
        if jobs > 1 && opts.select.fail_fast {
            // The cases after the first failure would run, and leave their files, before the
            // report could stop where a run in order stops.
            notes.push("--fail-fast runs the cases one at a time, to stop where they do".into());
            jobs = 1;
        }
        let everything = if opts.serial {
            Some("`serial = true` in the contract")
        } else if !opts.files.compare.is_empty() {
            Some("[diff.files] compare lists paths that every case may write")
        } else {
            None
        };
        if let Some(why) = everything.filter(|_| jobs > 1) {
            notes.push(format!("{why}: the cases run one at a time"));
        }
        let mut lanes: Vec<Lane> = specs
            .iter()
            .map(|case| match everything {
                Some(_) => Lane::Alone,
                None if case.serial => Lane::Alone,
                None => Lane::Files(files_of(opts, case)),
            })
            .collect();
        // A hard link is the file it links to, whatever it is called.
        one_name_each(lanes.iter_mut().filter_map(|lane| match lane {
            Lane::Files(files) => Some(files),
            Lane::Alone => None,
        }));
        if everything.is_none() && jobs > 1 {
            let apart = specs.iter().filter(|c| c.serial).count();
            if apart > 0 {
                notes.push(format!(
                    "{apart} case(s) have `serial = true` and run alone"
                ));
            }
        }
        let mut shared = SharedFiles::default();
        if everything.is_none() && jobs > 1 {
            let used = shared_inputs(&lanes);
            let files: Vec<Vec<PathBuf>> = lanes
                .iter()
                .map(|lane| match lane {
                    Lane::Files(files) => files.clone(),
                    Lane::Alone => Vec::new(),
                })
                .collect();
            shared = SharedFiles::new(opts, specs, &files);
            for lane in &mut lanes {
                if let Lane::Files(files) = lane {
                    files.retain(|f| !shared.holds(f));
                }
            }
            let apart = shared_inputs(&lanes);
            if used > apart {
                notes.push(format!(
                    "{} case(s) use an input file that another case uses and run together, each held to the file as it was: one that writes it, or beside it, runs alone",
                    used - apart
                ));
            }
            if apart > 0 {
                let how = if opts.inputs_read_only {
                    ""
                } else {
                    " (`inputs_read_only = true` in riir.toml lets them, on Linux and macOS; say it only if the programs just read their inputs: no lock on one, no cache for one beside it or elsewhere, or a difference can go unseen)"
                };
                notes.push(format!(
                    "{apart} case(s) use an input file that another case uses: they don't run together{how}"
                ));
            }
        }
        Plan {
            lanes,
            notes,
            jobs,
            shared,
        }
    }

    /// The case runs by itself, so its times are not those of a loaded machine.
    pub(super) fn alone(&self, index: usize) -> bool {
        self.jobs <= 1 || self.lanes.get(index) == Some(&Lane::Alone)
    }
}

/// The files a case reads or may edit, by their real path: two names for one file are one file.
fn files_of(opts: &DiffOptions, case: &CaseSpec) -> Vec<PathBuf> {
    case.input
        .iter()
        .chain(&case.stdin)
        .map(|path| real(&at(opts.dir.as_deref(), path)))
        .collect()
}

/// How many cases share a file with another one.
fn shared_inputs(lanes: &[Lane]) -> usize {
    let mut uses: BTreeMap<&PathBuf, usize> = BTreeMap::new();
    for lane in lanes {
        if let Lane::Files(files) = lane {
            let mut own: Vec<&PathBuf> = files.iter().collect();
            own.dedup();
            for file in own {
                *uses.entry(file).or_default() += 1;
            }
        }
    }
    lanes
        .iter()
        .filter(|lane| match lane {
            Lane::Files(files) => files.iter().any(|f| uses.get(f).is_some_and(|n| *n > 1)),
            Lane::Alone => false,
        })
        .count()
}

/// What a report says about cases that ran together.
#[derive(Debug, Clone, serde::Serialize)]
pub struct Parallel {
    pub jobs: usize,
    /// Cases that ran with nobody else: only their times mean anything.
    pub timed_alone: usize,
    /// Cases that had a timeout or an unstable answer while others ran, and were run again alone.
    /// Their report is that of the second run.
    pub rechecked: Vec<String>,
    /// What ran apart, and what the times of the others are worth.
    pub notes: Vec<String>,
}

impl Parallel {
    pub(super) fn of(
        plan: &Plan,
        specs: &[CaseSpec],
        rechecked: Vec<String>,
        timed: usize,
    ) -> Self {
        let mut notes = plan.notes.clone();
        let together = (0..specs.len()).filter(|i| !plan.alone(*i)).count();
        if together > 0 {
            notes.push(format!(
                "no speed is claimed from the {together} case(s) that ran while others did: the machine was loaded, and the times of a loaded one say nothing about a program"
            ));
        }
        if !rechecked.is_empty() {
            notes.push(format!(
                "{} case(s) timed out, died, answered differently or had a shared input written while others ran, and were run again alone: {}",
                rechecked.len(),
                rechecked.join(", ")
            ));
        }
        Parallel {
            jobs: plan.jobs,
            timed_alone: timed,
            rechecked,
            notes,
        }
    }
}

impl Parallel {
    /// What to tell the reader of the report, one note per line.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = vec![format!("jobs: {}, in the order of the contract", self.jobs)];
        lines.extend(self.notes.iter().cloned());
        lines
    }
}

struct State<T> {
    /// The next case to start.
    next: usize,
    /// The next one to hand over.
    consumed: usize,
    running: Vec<usize>,
    /// Somebody runs by itself.
    exclusive: bool,
    /// Cases that finished doubtful and wait for the others to stop, to run again.
    waiting: usize,
    done: BTreeMap<usize, (T, bool)>,
    stop: bool,
}

struct Shared<T> {
    state: Mutex<State<T>>,
    changed: Condvar,
}

impl<T> Shared<T> {
    fn lock(&self) -> MutexGuard<'_, State<T>> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(&self, state: MutexGuard<'a, State<T>>) -> MutexGuard<'a, State<T>> {
        self.changed
            .wait(state)
            .unwrap_or_else(PoisonError::into_inner)
    }

    fn stop(&self) {
        self.lock().stop = true;
        self.changed.notify_all();
    }
}

/// Makes everybody give up when a thread panics: nobody would wake the one that waits for it.
struct Stops<'a, T>(&'a Shared<T>);

impl<T> Drop for Stops<'_, T> {
    fn drop(&mut self) {
        if thread::panicking() {
            self.0.stop();
        }
    }
}

/// Run `work` for each case in `plan`, and give `consume` the results in order, with whether the
/// case had to run again. `consume` says whether to go on. `doubtful` tells the results that
/// loaded machines are known to cause: a case with one runs again when no other case is running.
///
/// At most twice as many results as jobs are held at any time, so memory is that many times what
/// one case captures, whatever the number of cases.
pub(super) fn run_ordered<T: Send>(
    plan: &Plan,
    work: impl Fn(usize) -> T + Sync,
    doubtful: impl Fn(&T) -> bool + Sync,
    mut consume: impl FnMut(usize, T, bool) -> bool,
) {
    let total = plan.lanes.len();
    if plan.jobs <= 1 {
        for index in 0..total {
            if !consume(index, work(index), false) {
                break;
            }
        }
        return;
    }
    let shared = Shared {
        state: Mutex::new(State {
            next: 0,
            consumed: 0,
            running: Vec::new(),
            exclusive: false,
            waiting: 0,
            done: BTreeMap::new(),
            stop: false,
        }),
        changed: Condvar::new(),
    };
    thread::scope(|scope| {
        let _stops = Stops(&shared);
        for _ in 0..plan.jobs.min(total) {
            scope.spawn(|| worker(&shared, plan, &work, &doubtful));
        }
        loop {
            let (index, value, again) = {
                let mut state = shared.lock();
                if state.consumed >= total {
                    break;
                }
                while !state.stop && !state.done.contains_key(&state.consumed) {
                    state = shared.wait(state);
                }
                let index = state.consumed;
                let Some((value, again)) = state.done.remove(&index) else {
                    break;
                };
                state.consumed += 1;
                (index, value, again)
            };
            shared.changed.notify_all();
            if !consume(index, value, again) {
                break;
            }
        }
        // Whoever is still running finishes its case, and nobody starts another.
        shared.stop();
    });
    plan.shared.restore();
}

fn worker<T>(
    shared: &Shared<T>,
    plan: &Plan,
    work: &impl Fn(usize) -> T,
    doubtful: &impl Fn(&T) -> bool,
) {
    let _stops = Stops(shared);
    let window = plan.jobs * 2;
    while let Some((index, alone)) = start(shared, plan, window) {
        if alone && plan.shared.written(index) {
            plan.shared.restore();
        }
        let first = work(index);
        // Asked first, to be noted for the cases to come.
        let disturbed = !alone && plan.shared.disturbed(index);
        let (value, again) = if !alone && (doubtful(&first) || disturbed) {
            // Its files go first: the second run uses the same places.
            drop(first);
            if !wait_for_quiet(shared, index) {
                return;
            }
            plan.shared.restore();
            (work(index), true)
        } else {
            (first, false)
        };
        let mut state = shared.lock();
        state.running.retain(|i| *i != index);
        if alone || again {
            state.exclusive = false;
        }
        state.done.insert(index, (value, again));
        drop(state);
        shared.changed.notify_all();
    }
}

/// Take the next case, once nothing it could disturb is running. `None`: nothing left to do.
fn start<T>(shared: &Shared<T>, plan: &Plan, window: usize) -> Option<(usize, bool)> {
    let mut state = shared.lock();
    loop {
        if state.stop || state.next >= plan.lanes.len() {
            return None;
        }
        let index = state.next;
        let lane = if plan.shared.written(index) {
            &Lane::Alone
        } else {
            &plan.lanes[index]
        };
        let free = !state.exclusive
            && state.waiting == 0
            && index < state.consumed + window
            && match lane {
                Lane::Alone => state.running.is_empty(),
                files => state.running.iter().all(|r| !plan.lanes[*r].clashes(files)),
            };
        if free {
            state.next += 1;
            state.running.push(index);
            state.exclusive |= *lane == Lane::Alone;
            return Some((index, *lane == Lane::Alone));
        }
        state = shared.wait(state);
    }
}

/// Stop being one of the running cases and wait until nobody is. `false`: the run was stopped.
fn wait_for_quiet<T>(shared: &Shared<T>, index: usize) -> bool {
    let mut state = shared.lock();
    state.running.retain(|i| *i != index);
    state.waiting += 1;
    shared.changed.notify_all();
    while !state.stop && (!state.running.is_empty() || state.exclusive) {
        state = shared.wait(state);
    }
    state.waiting -= 1;
    if state.stop {
        return false;
    }
    state.exclusive = true;
    state.running.push(index);
    true
}

mod shared;

#[cfg(test)]
mod tests;
