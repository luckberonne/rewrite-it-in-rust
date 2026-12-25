//! Pinning a reopened unit again when others have passed: they were judged by these rules, so the
//! new ones may be no weaker than theirs. What is the unit's own may change: that is what it was
//! reopened for.
//!
//! "Theirs" are the rules at the newest pin of a passed unit: what is weaker than those is
//! refused. What is weaker than any older pin is printed. What changed between an older pin
//! and the newest one was already in force when a unit passed with it: a driver that became a
//! dispatcher, a count that a later unit declared. Holding a reopen to the oldest pin would
//! refuse every project that grew.
//!
//! A program that the commands run is nobody's own while another passed unit has it: a pass was
//! judged through it.
//!
//! "Its own" is what the unit's first pin brought: the cases, the inputs and the programs the
//! commands run that were not there at the nearest pin before it (or at the commit before).

use super::state::{State, Status};
use crate::contract;
use crate::guard::{self, Base, Own, Snapshot};
use anyhow::{Result, bail};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    Some(String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Is `a` in the history of `b`?
fn before(dir: &Path, a: &str, b: &str) -> bool {
    git(dir, &["merge-base", "--is-ancestor", a, b]).is_some()
}

fn distance(dir: &Path, a: &str, b: &str) -> usize {
    git(dir, &["rev-list", "--count", &format!("{a}..{b}")])
        .and_then(|n| n.trim().parse().ok())
        .unwrap_or(usize::MAX)
}

fn contract_at(snapshot: &Snapshot) -> Option<contract::File> {
    let bytes = snapshot.read(Path::new(contract::FILE)).ok()??;
    contract::raw(&String::from_utf8_lossy(&bytes)).ok()
}

/// The files that judge at a commit: what is under an input, and what the commands run.
fn judges(dir: &Path, commit: &str) -> Result<(BTreeSet<PathBuf>, BTreeSet<String>)> {
    let snapshot = Snapshot::open(dir, commit)?;
    let mut files = BTreeSet::new();
    let mut cases = BTreeSet::new();
    if let Some(file) = contract_at(&snapshot) {
        for input in &file.diff.inputs {
            files.extend(snapshot.files(input)?.unwrap_or_default());
        }
        cases.extend(file.diff.cases.iter().map(|c| c.name.clone()));
    }
    let listed = git(
        dir,
        &["ls-tree", "-r", "--name-only", "-z", commit, "--", "."],
    );
    let all: Vec<String> = listed
        .unwrap_or_default()
        .split('\0')
        .filter(|p| !p.is_empty())
        .map(String::from)
        .collect();
    let helpers = crate::scan::helpers(dir, &all);
    files.extend(helpers.into_iter().map(PathBuf::from));
    Ok((files, cases))
}

/// What the first pin of the unit brought.
fn own(dir: &Path, st: &State, id: &str) -> Result<Own> {
    let Some(first) = st.unit.get(id).and_then(|e| e.reopened.first()) else {
        return Ok(Own::default());
    };
    let first = first.pin.as_str();
    let others = st.unit.iter().filter(|(other, _)| other.as_str() != id);
    let nearest = others
        .filter_map(|(_, e)| e.pin.as_deref())
        .filter(|p| *p != first && before(dir, p, first))
        .min_by_key(|p| distance(dir, p, first));
    let parent = format!("{first}^");
    let parent_exists = git(dir, &["rev-parse", "--verify", "--quiet", &parent]).is_some();
    let Some(earlier) = nearest
        .map(String::from)
        .or(parent_exists.then_some(parent))
    else {
        return Ok(Own::default());
    };
    let (files, cases) = judges(dir, first)?;
    let (old_files, old_cases) = judges(dir, &earlier)?;
    Ok(Own {
        files: files.difference(&old_files).cloned().collect(),
        cases: cases.difference(&old_cases).cloned().collect(),
    })
}

/// What is under an input of the contract at a commit.
fn input_files(snapshot: &Snapshot) -> Result<BTreeSet<PathBuf>> {
    let mut all = BTreeSet::new();
    if let Some(file) = contract_at(snapshot) {
        for input in &file.diff.inputs {
            all.extend(snapshot.files(input)?.unwrap_or_default());
        }
    }
    Ok(all)
}

/// The rules of the contract that are weaker now than at the pin of any unit that passed, or at an
/// earlier pin of `id` itself, with the unit and its commit. A pin does not refuse them unless they are weaker than the newest ones; a
/// person has to see them.
pub fn weaker(dir: &Path, st: &State, id: Option<&str>) -> Vec<String> {
    let mut pins: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for (other, e) in &st.unit {
        if let (Status::Passed, Some(pin)) = (e.status, e.pin.as_deref()) {
            pins.entry(pin).or_default().push(other);
        }
    }
    // And what the unit itself was pinned with before it was reopened.
    let this = id.and_then(|id| Some((id, st.unit.get(id)?)));
    let taken_back = st.reopened();
    for (id, e) in this.into_iter().chain(taken_back) {
        for earlier in &e.reopened {
            let units = pins.entry(earlier.pin.as_str()).or_default();
            if !units.contains(&id) {
                units.push(id);
            }
        }
    }
    if pins.is_empty() {
        return Vec::new();
    }
    let own = id.and_then(|id| own(dir, st, id).ok()).unwrap_or_default();
    let path = dir.join(contract::FILE);
    let mut found: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (pin, units) in pins {
        let short: String = pin.chars().take(10).collect();
        let than = format!("{} at {short}", units.join(", "));
        match guard::check_except(&path, &Base::Ref(pin.to_string()), own.clone()) {
            Ok(verdict) => {
                for f in verdict.findings.iter().filter(|f| f.kind == "loosened") {
                    let rule = format!("{}: {}", f.key, f.what);
                    found.entry(rule).or_default().push(than.clone());
                }
            }
            Err(e) => found
                .entry(format!("could not compare the rules: {e:#}"))
                .or_default()
                .push(than),
        }
    }
    found
        .into_iter()
        .map(|(rule, than)| format!("{rule} (weaker than for {})", than.join("; ")))
        .collect()
}

/// What is weaker than at the newest pin of another unit, passed or not: the contract is one for
/// all of them, and a unit pinned after it was loosened is judged by the loose one. Only said, at
/// the pin: another unit may have its reasons, and a person can tell.
pub fn weaker_than_newest(dir: &Path, st: &State, id: &str) -> Vec<String> {
    let pins: Vec<(&str, &str)> = st
        .unit
        .iter()
        .filter(|(other, _)| other.as_str() != id)
        .filter_map(|(other, e)| Some((other.as_str(), e.pin.as_deref()?)))
        .collect();
    let own = own(dir, st, id).unwrap_or_default();
    let path = dir.join(contract::FILE);
    let mut found = BTreeSet::new();
    let newest = pins.iter().filter(|(_, pin)| {
        !pins
            .iter()
            .any(|(_, later)| later != pin && before(dir, pin, later))
    });
    for (other, pin) in newest {
        let base = Base::Commit(pin.to_string());
        // What cannot be compared is said where the pin is used.
        let Ok(verdict) = guard::check_except(&path, &base, own.clone()) else {
            continue;
        };
        let short: String = pin.chars().take(10).collect();
        for f in verdict.findings.iter().filter(|f| f.kind == "loosened") {
            found.insert(format!("{}: {} (since {other} at {short})", f.key, f.what));
        }
    }
    found.into_iter().collect()
}

/// The programs that the commands run and that are not what they were at the pin that was taken
/// back, with that pin. The rules can be equal and the port still be judged by another program.
pub fn changed_programs(dir: &Path, st: &State, id: &str, commit: &str) -> Result<Vec<String>> {
    let Some(was) = st.unit.get(id).and_then(|e| e.reopened.last()) else {
        return Ok(Vec::new());
    };
    let before = Snapshot::open(dir, &was.pin)?;
    let now = Snapshot::open(dir, commit)?;
    let mut programs = BTreeSet::new();
    for (pin, snapshot) in [(was.pin.as_str(), &before), (commit, &now)] {
        let inputs = input_files(snapshot)?;
        programs.extend(judges(dir, pin)?.0.difference(&inputs).cloned());
    }
    let mut changed = Vec::new();
    for program in programs {
        let same = match (before.read(&program)?, now.read(&program)?) {
            (Some(a), Some(b)) => guard::same_content(&a, &b),
            (a, b) => a.is_none() && b.is_none(),
        };
        if !same {
            changed.push(program.display().to_string());
        }
    }
    Ok(changed)
}

/// Refuse the pin when a unit that passed had stronger rules.
pub fn check(dir: &Path, st: &State, id: &str, commit: &str) -> Result<()> {
    let passed: Vec<(&str, &str)> = st
        .unit
        .iter()
        .filter(|(_, e)| e.status == Status::Passed)
        .filter_map(|(other, e)| Some((other.as_str(), e.pin.as_deref()?)))
        .collect();
    if passed.is_empty() {
        return Ok(());
    }
    // What is compared is what is on disk, so that is what has to be pinned.
    let head = git(dir, &["rev-parse", "HEAD"]).unwrap_or_default();
    let dirty = git(dir, &["status", "--porcelain", "--", contract::FILE]).unwrap_or_default();
    if head.trim() != commit || !dirty.is_empty() {
        bail!(
            "{id} is pinned again while other units stand passed: commit the rules and pin at HEAD"
        );
    }
    let own = own(dir, st, id)?;
    let path = dir.join(contract::FILE);
    let original = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| contract::raw(&t).ok())
        .and_then(|f| f.gate.original);
    let mut found = BTreeSet::new();
    let mut others = BTreeSet::new();
    // The newest: no other passed pin comes after it.
    let newest = passed.iter().filter(|(_, pin)| {
        !passed
            .iter()
            .any(|(_, later)| later != pin && before(dir, pin, later))
    });
    for (other, pin) in newest {
        let verdict = guard::check_except(&path, &Base::Ref(pin.to_string()), own.clone())?;
        // The programs have a rule of their own below: a unit may change its own driver.
        for f in verdict
            .findings
            .into_iter()
            .filter(|f| f.key != guard::PROGRAMS)
        {
            found.insert(format!("{} (since {other}): {}", f.key, f.what));
        }
        if let Some(original) = &original {
            let base = Snapshot::open(dir, pin)?;
            let what = guard::changed(&base, dir, original, &|_| false)?;
            found.extend(what.map(|w| format!("the original (since {other}): {w}")));
        }
    }
    // A program that the commands run judged every passed unit that had it: it is nobody's own
    // while one of them stands. It is compared with its newest state that counts, the latest pin of
    // a passed unit, or the pin being taken back if that is newer.
    let was = st.unit.get(id).and_then(|e| e.reopened.last());
    let mut latest = was.map(|r| r.pin.as_str());
    for (_, pin) in &passed {
        if latest.is_none_or(|l| before(dir, l, pin)) {
            latest = Some(pin);
        }
    }
    if let Some(latest) = latest {
        let base = Snapshot::open(dir, latest)?;
        let mut used: BTreeMap<PathBuf, Vec<&str>> = BTreeMap::new();
        for (other, pin) in &passed {
            let (helpers, _) = judges(dir, pin)?;
            let theirs = Snapshot::open(dir, pin)?;
            let inputs = input_files(&theirs)?;
            for helper in helpers.difference(&inputs) {
                if theirs.read(helper)?.is_some() {
                    used.entry(helper.clone()).or_default().push(other);
                }
            }
        }
        for (helper, units) in used {
            let was = base.read(&helper)?;
            let now = std::fs::read(dir.join(&helper)).ok();
            let same = match (&was, &now) {
                (Some(a), Some(b)) => guard::same_content(a, b),
                (a, b) => a.is_none() && b.is_none(),
            };
            if !same {
                found.insert(format!(
                    "`{}` changed: it judged {} too",
                    helper.display(),
                    units.join(", ")
                ));
                others.extend(units.iter().map(|u| u.to_string()));
            }
        }
    }
    if found.is_empty() {
        return Ok(());
    }
    let shown: Vec<String> = found.iter().take(6).cloned().collect();
    let reopen = if others.is_empty() {
        String::new()
    } else {
        let all: Vec<String> = others.into_iter().collect();
        format!(
            "\nTo change a program that judged them too, a person reopens them together: `cargo riir unit reopen {id} {} --reason \"…\"`",
            all.join(" ")
        )
    };
    bail!(
        "{id} cannot be pinned with these rules: units that passed were judged by stronger ones. Only the cases and inputs that {id} brought may change, and a program that no other passed unit had.\n  {}\nUndo these changes, or a person starts the unit over with `cargo riir unit forget {id} --restart` and judges the passed units again{reopen}",
        shown.join("\n  ")
    )
}
