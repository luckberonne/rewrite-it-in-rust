//! Pinning a reopened unit again when others have passed: they were judged by these rules, so the
//! new ones may be no weaker than theirs. What is the unit's own may change: that is what it was
//! reopened for.
//!
//! "Theirs" are the rules at the newest pin of a passed unit. What changed between an older pin
//! and that one was already in force when a unit passed with it: a driver that became a
//! dispatcher, a count that a later unit declared. Holding a reopen to the oldest pin would
//! refuse every project that grew.
//!
//! "Its own" is what the unit's first pin brought: the cases, the inputs and the programs the
//! commands run that were not there at the nearest pin before it (or at the commit before).

use super::state::{State, Status};
use crate::contract;
use crate::guard::{self, Base, Own, Snapshot};
use anyhow::{Result, bail};
use std::collections::BTreeSet;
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
    // The newest: no other passed pin comes after it.
    let newest = passed.iter().filter(|(_, pin)| {
        !passed
            .iter()
            .any(|(_, later)| later != pin && before(dir, pin, later))
    });
    for (other, pin) in newest {
        let verdict = guard::check_except(&path, &Base::Ref(pin.to_string()), own.clone())?;
        for f in verdict.findings {
            found.insert(format!("{} (since {other}): {}", f.key, f.what));
        }
        if let Some(original) = &original {
            let base = Snapshot::open(dir, pin)?;
            let what = guard::changed(&base, dir, original, &|_| false)?;
            found.extend(what.map(|w| format!("the original (since {other}): {w}")));
        }
    }
    // The programs that the commands run judge every unit. The newest state of them that counts is
    // the latest pin of a passed unit, or the pin being taken back if that is newer.
    let was = st.unit.get(id).and_then(|e| e.reopened.last());
    let mut latest = was.map(|r| r.pin.as_str());
    for (_, pin) in &passed {
        if latest.is_none_or(|l| before(dir, l, pin)) {
            latest = Some(pin);
        }
    }
    if let Some(latest) = latest {
        let base = Snapshot::open(dir, latest)?;
        let (helpers, _) = judges(dir, latest)?;
        let inputs: BTreeSet<PathBuf> = match contract_at(&base) {
            Some(f) => {
                let mut all = BTreeSet::new();
                for input in &f.diff.inputs {
                    all.extend(base.files(input)?.unwrap_or_default());
                }
                all
            }
            None => BTreeSet::new(),
        };
        for helper in helpers.difference(&inputs) {
            if own.files.contains(helper) {
                continue;
            }
            let was = base.read(helper)?;
            let now = std::fs::read(dir.join(helper)).ok();
            let same = match (&was, &now) {
                (Some(a), Some(b)) => guard::same_content(a, b),
                (a, b) => a.is_none() && b.is_none(),
            };
            if !same {
                found.insert(format!(
                    "`{}` changed: the commands run it for more units than this one",
                    helper.display()
                ));
            }
        }
    }
    if found.is_empty() {
        return Ok(());
    }
    let shown: Vec<String> = found.iter().take(6).cloned().collect();
    bail!(
        "{id} cannot be pinned with these rules: units that passed were judged by stronger ones. Only the cases, inputs and drivers that {id} brought may change.\n  {}\nUndo these changes, or a person starts the unit over with `cargo riir unit forget {id} --restart` and judges the passed units again",
        shown.join("\n  ")
    )
}
