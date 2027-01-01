//! `cargo riir unit`: the moves between states, and the two halves of `gate --unit`.

use super::state::{self, Note, State, Status};
use super::{PLAN_FILE, mark_ported, pick, progress};
use crate::scan::ScanReport;
use crate::{contract, guard};
use anyhow::{Result, bail};
use clap::Subcommand;
use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, ExitCode};

#[derive(Debug, Subcommand)]
pub enum Action {
    /// Fix the cases of a unit at a commit, before porting it. From then on `gate --unit` compares with it.
    /// Pinning it again is taken only if the contract is no weaker than at that pin (the rules of `guard`).
    Pin {
        /// The unit, as `cargo riir next` names it.
        id: String,
        /// Pin everything there is to port as one unit called `id`, for a port that is not made
        /// unit by unit. Before any other unit is pinned.
        #[arg(long)]
        whole: bool,
        /// With `--whole`, only what is under these paths; the rest is left out.
        #[arg(value_name = "PATH", requires = "whole")]
        paths: Vec<String>,
        /// The commit that has the contract and the cases. Default: HEAD, which must have no uncommitted change to riir.toml.
        #[arg(long, default_value = "HEAD")]
        commit: String,
    },
    /// Set a unit aside, with the reason. Units that need it wait; the rest go on.
    Park {
        id: String,
        #[arg(long)]
        reason: String,
    },
    /// Take a unit back from the parked ones, to the state it had.
    Unpark { id: String },
    /// Drop the entry of a unit that was split or renamed. Never one that passed.
    Forget {
        id: String,
        /// For a person who pinned the wrong cases: drop the entry of a unit that is still in the
        /// scan, to pin it again. The agent hooks refuse this flag.
        #[arg(long)]
        restart: bool,
    },
    /// For a person whose cases or driver turned out wrong: take the pin back, also of a unit that
    /// passed. It is pending again, the rules can be edited, and it is pinned and gated like the
    /// first time. Several at once when they share a driver. The gate shows the reason. The agent
    /// hooks refuse it.
    Reopen {
        #[arg(required = true, value_name = "ID")]
        ids: Vec<String>,
        #[arg(long)]
        reason: String,
    },
    /// Keep a question for the person on disk, so that it is not lost with the session.
    /// `cargo riir next --resume` shows it until it is answered.
    Ask {
        question: String,
        /// The unit it is about. Default: the one in progress, if there is one.
        #[arg(long, value_name = "ID")]
        unit: Option<String>,
    },
    /// Write down what the person answered to a question. It is a note: no check reads it.
    Answer {
        /// Its number, as `cargo riir unit ask` and `next --resume` print it.
        number: usize,
        answer: String,
    },
}

/// The units there are now, as `next` sees them.
fn survey(dir: &Path) -> Result<ScanReport> {
    let plan = std::fs::read_to_string(dir.join(PLAN_FILE)).ok();
    Ok(super::survey(dir, plan.as_deref(), &state::load(dir)?, false)?.0)
}

fn git(dir: &Path, args: &[&str]) -> Option<std::process::Output> {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()
}

/// The commit `name` points at, as a full hash, if git knows it.
fn commit_of(dir: &Path, name: &str) -> Result<String> {
    let spec = format!("{name}^{{commit}}");
    match git(dir, &["rev-parse", "--verify", "--quiet", &spec]) {
        Some(o) if o.status.success() => Ok(String::from_utf8_lossy(&o.stdout).trim().to_string()),
        Some(_) => bail!(
            "git has no commit `{name}` here: give a commit that exists (`git log` lists them)"
        ),
        None => bail!("cannot run `git`: the cases are pinned to a commit"),
    }
}

/// The contract is in the commit, and the commit is part of this branch.
fn check_pin(dir: &Path, commit: &str, typed: &str) -> Result<()> {
    let contract = crate::contract::FILE;
    let listed = git(dir, &["ls-tree", "--name-only", commit, "--", contract]);
    if !listed.is_some_and(|o| !o.stdout.is_empty()) {
        bail!(
            "{contract} is not in commit `{typed}`: commit the contract and its cases first, then pin"
        );
    }
    let ancestor = git(dir, &["merge-base", "--is-ancestor", commit, "HEAD"]);
    if !ancestor.is_some_and(|o| o.status.success()) {
        bail!("`{typed}` is not in the history of HEAD: pin a commit of this branch");
    }
    if typed == "HEAD" {
        let dirty = git(dir, &["status", "--porcelain", "--", contract]);
        if dirty.is_some_and(|o| !o.stdout.is_empty()) {
            bail!(
                "{contract} has uncommitted changes: commit the cases first, the pin is the commit"
            );
        }
        super::pin_files::check(dir)?;
        super::pin_files::can_be_fuzzed(dir)?;
    }
    super::pin_files::in_commit(dir, commit)
}

pub fn run(dir: &Path, action: Action) -> Result<ExitCode> {
    match action {
        Action::Pin {
            id,
            whole,
            paths,
            commit,
        } => pin(dir, &id, &commit, whole.then_some(paths.as_slice()))?,
        Action::Park { id, reason } => {
            // The scan runs under the lock: another park rewriting the state file in the middle
            // of the walk is an error on Windows.
            state::note(dir, |s| s.park(&known_unit(dir, &id)?, &reason))?;
            println!(
                "Parked {id}: {reason}. `cargo riir next` goes on with what does not need it."
            );
        }
        Action::Unpark { id } => {
            let back = state::note(dir, |s| s.unpark(&id))?;
            println!("{id} is {back} again.");
        }
        Action::Forget { id, restart } => {
            if !restart {
                still_there(dir, &id)?;
            }
            state::note(dir, |s| s.forget(&id))?;
            println!("Forgot {id}: it is pending again, as if the tool had never seen it.");
        }
        Action::Reopen { ids, reason } => {
            let mut leads = Vec::new();
            for id in ids {
                let lead = lead_of(dir, &id)?;
                if !leads.contains(&lead) {
                    leads.push(lead);
                }
            }
            // All or none. One that is reopened already is left as it is, so that the command a
            // refused pin prints can name them all.
            let mut had = Vec::new();
            state::note(dir, |s| {
                let mut taken = 0;
                for id in &leads {
                    if !s.is_reopened(id) {
                        let runs = s.reopen(id, &reason)?;
                        had.extend((runs > 0).then(|| format!("{id} {runs}")));
                        taken += 1;
                    }
                }
                if taken == 0 {
                    s.reopen(&leads[0], &reason)?;
                }
                Ok(())
            })?;
            let pins: Vec<String> = leads
                .iter()
                .map(|id| format!("`cargo riir unit pin {id}`"))
                .collect();
            println!(
                "{} pending again and the rules can be edited. Correct them, prove them with `cargo riir diff --self-check`, commit, and {}. Each is judged by `gate --unit` again.",
                match leads.as_slice() {
                    [one] => format!("{one} is"),
                    _ => format!("{} are", leads.join(", ")),
                },
                pins.join(", ")
            );
            if !had.is_empty() {
                println!(
                    "Gate runs under the pin taken back: {}. The count starts again.",
                    had.join(", ")
                );
            }
        }
        Action::Ask { question, unit } => {
            let unit = unit.map(|id| lead_of(dir, &id)).transpose()?;
            let number = state::note(dir, |s| {
                let current = s.in_flight();
                let current = (current.len() == 1).then(|| current[0].clone());
                s.ask(unit.or(current).as_deref(), &question)
            })?;
            println!(
                "Question {number} is kept in {}: `cargo riir next --resume` shows it. The person keeps their answer with `cargo riir unit answer {number} \"…\"` (the agent hooks refuse it to an agent).",
                state::FILE
            );
        }
        Action::Answer { number, answer } => {
            state::note(dir, |s| s.answer(number, &answer))?;
            println!("Question {number} is answered.");
        }
    }
    Ok(ExitCode::SUCCESS)
}

/// The id the state uses for `id`: one it has already, or a unit of the scan.
fn lead_of(dir: &Path, id: &str) -> Result<String> {
    if state::load(dir)?.unit.contains_key(id) {
        return Ok(id.to_string());
    }
    known_unit(dir, id)
}

/// The id the state uses for `id`, which the scan must know: a typo parked by mistake would
/// wait for nothing, and the unit meant would stay in the way.
fn known_unit(dir: &Path, id: &str) -> Result<String> {
    let report = survey(dir)?;
    let groups = pick::groups(&report);
    if let Some(g) = groups.iter().find(|g| g.includes(id)) {
        return Ok(g.lead.clone());
    }
    let ids: Vec<&str> = groups
        .iter()
        .flat_map(|g| g.members.iter().map(|u| u.id.as_str()))
        .collect();
    let close = close_names(&ids, id);
    if close.is_empty() {
        bail!("no unit `{id}` in the scan: `cargo riir next` names the units");
    }
    bail!(
        "no unit `{id}` in the scan: did you mean {}?",
        close
            .iter()
            .map(|c| format!("`{c}`"))
            .collect::<Vec<_>>()
            .join(", ")
    )
}

/// Up to three names that contain `typed` or are contained in it, or that start the same way.
fn close_names(names: &[&str], typed: &str) -> Vec<String> {
    let typed = typed.to_lowercase();
    let head: String = typed.chars().take(3).collect();
    let mut close: Vec<&str> = names
        .iter()
        .copied()
        .filter(|n| {
            let n = n.to_lowercase();
            n.contains(&typed) || typed.contains(&n) || (head.len() == 3 && n.starts_with(&head))
        })
        .collect();
    close.sort_by_key(|n| n.len().abs_diff(typed.len()));
    close.into_iter().take(3).map(String::from).collect()
}

/// `forget` is for a unit the scan no longer finds. One that is still there and has its rules
/// frozen would be pinned again at a commit with other rules, which is the way round the pin.
fn still_there(dir: &Path, id: &str) -> Result<()> {
    let st = state::load(dir)?;
    let Some(entry) = st.unit.get(id).filter(|e| e.status != Status::Passed) else {
        return Ok(());
    };
    // Parked or not: `park` and then `forget` would be the same way round.
    let why = if entry.pin.is_some() {
        "its rules are frozen at the pin: forgetting it would let it be pinned again at other rules"
    } else if !entry.reopened.is_empty() {
        "its pin was taken back: forgetting it would hide that from the gate"
    } else {
        return Ok(());
    };
    // The name of a unit written by hand is a row that anyone can edit: its files say what it is.
    if let Some(file) = entry.files.iter().find(|f| dir.join(f).is_file()) {
        bail!(
            "`{file}` of {id} is still there and {why}, under any name in the plan. To put it aside, `cargo riir unit park {id} --reason ...`. A person who wants to split it, or who pinned the wrong cases, starts over with `cargo riir unit forget {id} --restart`"
        );
    }
    let report = survey(dir)?;
    let found =
        report.units.iter().any(|u| u.id == id) || report.cycles.iter().flatten().any(|c| c == id);
    if found {
        bail!(
            "{id} is still in the scan and {why}. Split or rename the original first; to put it aside, `cargo riir unit park {id} --reason ...`. A person who pinned the wrong cases starts over with `cargo riir unit forget {id} --restart`"
        );
    }
    Ok(())
}

/// `whole` is `Some` with `--whole`, with the paths that limit it.
fn pin(dir: &Path, id: &str, typed: &str, whole: Option<&[String]>) -> Result<()> {
    let commit = commit_of(dir, typed)?;
    check_pin(dir, &commit, typed)?;
    let st = state::load(dir)?;
    let plan = std::fs::read_to_string(dir.join(PLAN_FILE)).ok();
    // With `--whole` the parts are read again, as the scan and the plan have them now.
    let none = State::default();
    let seen = if whole.is_some() { &none } else { &st };
    let mut report = super::survey(dir, plan.as_deref(), seen, false)?.0;
    let (parts, left) = super::whole::to_pin(&mut report, &st, id, whole, dir)?;
    let groups = pick::groups(&report);
    let Some(g) = groups.iter().find(|g| g.includes(id)) else {
        let by_hand = if crate::plan::unread(&report, &report.units).is_empty() {
            String::new()
        } else {
            format!(
                " For files the scan does not read, write the unit in {PLAN_FILE} first: | [ ] | `{id}` | `its file` |"
            )
        };
        bail!(
            "no unit `{id}` in the scan: `cargo riir next` names the units. To port the whole program as one unit: `cargo riir unit pin {id} --whole`.{by_hand}"
        );
    };
    let mut p = progress(&st, plan.as_deref());
    mark_ported(&mut p, &st, &report, dir);
    if g.members.iter().all(|u| p.done.contains(&u.id)) {
        bail!("{} is already ported: nothing to pin", g.lead);
    }
    // A reopened unit was portable when it was pinned. What it imports now may be the wiring of
    // its own port, such as the module that loads the extension.
    if !st.is_reopened(&g.lead)
        && let Some(why) = pick::why_blocked(g, &groups, &p)
    {
        bail!("{} cannot be ported yet: it {why}", g.lead);
    }
    let lead = g.lead.clone();
    let (members, files, sources) = match parts {
        Some(all) => (all.members, all.files.clone(), all.files),
        None => {
            let by_hand = g.members.iter().filter(|u| crate::plan::is_by_hand(u));
            let files: Vec<String> = by_hand.flat_map(|u| u.files.clone()).collect();
            let sources = g.members.iter().flat_map(|u| u.files.clone()).collect();
            (g.ids(), files, sources)
        }
    };
    if st.is_reopened(&lead) {
        super::repin::check(dir, &st, &lead, &commit)?;
    }
    let elsewhere = match whole {
        Some(_) => None,
        None => super::runs_the_program(dir, &report, &members),
    };
    let had = super::again::check(dir, &st, &lead, &sources, &commit)?;
    state::update(dir, |s| {
        s.refuse_held(&lead, &sources)?;
        s.pin(&lead, &commit, &members, &files)?;
        if let Some(e) = s.unit.get_mut(&lead) {
            e.sources = sources;
        }
        Ok(())
    })?;
    let short: String = commit.chars().take(10).collect();
    let again = had.map_or(String::new(), |had| {
        format!(" again: the contract is no weaker than at its pin {had}")
    });
    println!("Pinned {lead} at {short}{again}. Port it, then `cargo riir gate --unit {lead}`.");
    if let Some(warning) = crate::contract::no_original(&dir.join(crate::contract::FILE)) {
        println!("Warning: {warning}.");
    }
    if let Some(warning) = elsewhere {
        println!("Warning: {warning}.");
    }
    if !left.is_empty() {
        println!("Left out of {lead}, and not ported by it: show this to the person.");
        for file in &left {
            println!("  {file}");
        }
    }
    let programs = super::repin::changed_programs(dir, &st, &lead, &commit)?;
    if let Some(was) = st.unit.get(&lead).and_then(|e| e.reopened.last())
        && !programs.is_empty()
    {
        let before: String = was.pin.chars().take(10).collect();
        println!(
            "Programs that the commands run changed since the pin at {before}: show this to the person (`git diff {before} {short}`)."
        );
        for program in programs {
            println!("  {program}");
        }
    }
    let weaker = super::repin::weaker(dir, &st, Some(&lead));
    if !weaker.is_empty() {
        println!("Weaker than what passed units were judged by: show this to the person.");
        for line in &weaker {
            println!("  {line}");
        }
    }
    // Once is enough: what was just said against a passed unit is not said again.
    let mut others = super::repin::weaker_than_newest(dir, &st, &lead);
    others.retain(|line| {
        let rule = line
            .rsplit_once(" (since ")
            .map_or(line.as_str(), |(r, _)| r);
        !weaker.iter().any(|said| said.starts_with(rule))
    });
    if !others.is_empty() {
        println!("Weaker than at the newest pin of another unit: show this to the person.");
        for line in others {
            println!("  {line}");
        }
    }
    let unused = super::reach::not_in_use(dir, &state::load(dir)?, &report);
    if !unused.is_empty() {
        let ids: Vec<&str> = unused.iter().map(|u| u.unit.as_str()).collect();
        println!(
            "{} unit(s) passed and are not in use yet: {}.",
            ids.len(),
            ids.join(", ")
        );
    }
    Ok(())
}

/// Before `gate --unit`: the unit may be gated, and the base is its pin. A `--base` that names
/// another commit is refused, since the pin is what keeps the agent from choosing its own rules.
pub fn start_gate(dir: &Path, id: &str, base: Option<&str>) -> Result<String> {
    let st = state::load(dir)?;
    let pin = st.gateable(id)?.to_string();
    if let Some(b) = base {
        let given = commit_of(dir, b)?;
        if given != pin {
            bail!(
                "{id} was pinned at {}, and --base says {}: the gate for a unit compares with its pin",
                &pin[..pin.len().min(10)],
                &given[..given.len().min(10)]
            );
        }
    }
    Ok(pin)
}

/// During `gate --unit`: does the program reach the unit?
pub fn reach_of(dir: &Path, id: &str) -> Result<super::reach::Reach> {
    let st = state::load(dir)?;
    let report = survey(dir)?;
    let mut all = super::reach::of_passed(dir, &st, &report, Some(id));
    all.remove(id)
        .ok_or_else(|| anyhow::anyhow!("{id} has no entry"))
}

/// After `gate --unit`: record the run. Only a passing one makes the unit `passed`.
pub fn finish_gate(
    dir: &Path,
    id: &str,
    passed: bool,
    fingerprint: &str,
    in_use: bool,
) -> Result<Note> {
    state::update(dir, |s: &mut State| {
        let note = s.record(id, passed, fingerprint)?;
        if let Some(e) = s.unit.get_mut(id).filter(|_| passed) {
            e.in_use = Some(in_use);
        }
        Ok(note)
    })
}

/// A word of warning when the pin of the unit is not what the committed history of
/// `riir.migrate.toml` says it was: the file is believed, so a pin moved by hand shows here.
/// `None` when the file has no history (not committed yet) or never said anything else.
pub fn pin_caveat(dir: &Path, id: &str) -> Option<String> {
    let entry = state::load(dir).ok()?.unit.get(id)?.clone();
    let now = entry.pin.clone()?;
    let short = |h: &str| h.chars().take(10).collect::<String>();
    let reopened = entry.reopened.last().map(|last| {
        format!(
            "the rules of {id} were changed after they were pinned: a person took back the pin {} ({}), and it is now {}. What changed: `git diff {} {}`",
            short(&last.pin),
            last.reason,
            short(&now),
            short(&last.pin),
            short(&now)
        )
    });
    let said: Vec<String> = reopened
        .into_iter()
        .chain(moved_by_hand(dir, id, &entry, &now))
        .collect();
    (!said.is_empty()).then(|| said.join(". "))
}

/// The committed history of the file says another pin, and nobody took that one back.
fn moved_by_hand(dir: &Path, id: &str, entry: &state::Entry, now: &str) -> Option<String> {
    let short = |h: &str| h.chars().take(10).collect::<String>();
    let log = git(dir, &["log", "--format=%H", "--", state::FILE])?;
    for commit in String::from_utf8_lossy(&log.stdout).lines() {
        let spec = format!("{commit}:./{}", state::FILE);
        let shown = git(dir, &["show", &spec])?;
        let Ok(old) = toml::from_str::<State>(&String::from_utf8_lossy(&shown.stdout)) else {
            continue;
        };
        if let Some(was) = old.unit.get(id).and_then(|e| e.pin.as_deref())
            && was != now
            && !entry.reopened.iter().any(|r| r.pin == was)
            && !held_since(dir, was, now)
        {
            return Some(format!(
                "the pin of {id} is {}, and {} said {} in the history of {}: was it moved by hand? Read the history of that file",
                short(now),
                short(commit),
                short(was),
                state::FILE
            ));
        }
    }
    None
}

/// Whether `unit pin` would have taken a second pin from `was` to `now`, and had a reason to:
/// something that judges changed between them (the contract, a case, a test, a driver) and nothing
/// is weaker. Then nothing was chosen by moving it, whoever did. A pin moved over the state file
/// and the port's code is another matter.
fn held_since(dir: &Path, was: &str, now: &str) -> bool {
    let ahead = git(dir, &["merge-base", "--is-ancestor", was, now]);
    let new_rules = || {
        let changed = ["diff", "--name-only", "--relative", "-z", was, now];
        git(dir, &changed).is_some_and(|o| {
            let changed = String::from_utf8_lossy(&o.stdout);
            changed.split('\0').any(judging(dir))
        })
    };
    ahead.is_some_and(|o| o.status.success())
        && new_rules()
        && crate::gate::against(dir, was).is_ok_and(|weaker| weaker.is_empty())
}

/// Whether a path is something that judges the port: the contract and its known failures, what
/// `guard` compares for it (the corpus, the recording, the files of the cases), the original, the
/// programs that the commands run, or anything under `tests`. Notes and the port's code are not.
fn judging(dir: &Path) -> impl Fn(&str) -> bool {
    let text = std::fs::read_to_string(dir.join(contract::FILE)).unwrap_or_default();
    let mut paths = vec![PathBuf::from(contract::FILE), "riir-known.toml".into()];
    let mut programs = BTreeMap::new();
    if let Ok(file) = contract::raw(&text) {
        paths.extend(guard::judged(dir, &file));
        paths.extend(file.diff.old_sources.clone());
        paths.extend(file.gate.original.clone());
        let listed = git(dir, &["ls-files", "-z"]).map(|o| o.stdout);
        let listed = String::from_utf8_lossy(&listed.unwrap_or_default()).into_owned();
        let known = listed.split('\0').filter(|p| !p.is_empty()).collect();
        let read = |rel: &str| std::fs::read_to_string(dir.join(rel)).unwrap_or_default();
        programs = crate::scan::judge_programs(&file, &known, &read);
    }
    // `./cases` is `cases`.
    let paths: Vec<PathBuf> = paths
        .iter()
        .map(|p| p.components().filter(|c| *c != Component::CurDir).collect())
        .collect();
    move |path| {
        let at = Path::new(path);
        programs.contains_key(path)
            || at.components().any(|c| c.as_os_str() == "tests")
            || paths.iter().any(|p| !path.is_empty() && at.starts_with(p))
    }
}

#[cfg(test)]
mod tests {
    use super::close_names;

    #[test]
    fn close_names_are_the_ones_that_look_like_the_typo() {
        let names = ["parser", "parse_utils", "lexer", "io/reader"];
        assert_eq!(close_names(&names, "pars"), ["parser", "parse_utils"]);
        assert_eq!(close_names(&names, "reader"), ["io/reader"]);
        assert!(close_names(&names, "zzz").is_empty());
    }
}
