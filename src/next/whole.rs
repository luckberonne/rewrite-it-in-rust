//! The whole program as one unit, for a port that is not made unit by unit:
//! `cargo riir unit pin <name> --whole`.
//!
//! The state keeps it as it keeps a cycle: the name, with what it is made of as members (the units
//! of the scan, and the files in none) and the files. Nothing new is written in
//! `riir.migrate.toml`, so an earlier version still reads it.

use super::state::{Entry, State};
use super::{FILE, PLAN_FILE};
use crate::lang::Lang;
use crate::scan::{ScanReport, Unit, count_code};
use anyhow::{Result, bail};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;

/// What a whole unit is made of: its members and its files.
pub(super) struct Parts {
    pub members: Vec<String>,
    pub files: Vec<String>,
}

/// Members and files at once. Only a whole program has both: a cycle of the scan keeps no files,
/// and a unit written by hand has no members, as nobody reads what it imports.
pub(super) fn is_one(e: &Entry) -> bool {
    !e.members.is_empty() && !e.files.is_empty()
}

/// The entry of the state that is a whole program: it has members and files, and the scan has no
/// unit of its name, which tells it from a cycle and from a unit written by hand.
pub(super) fn entry<'a>(st: &'a State, r: &ScanReport) -> Option<(&'a str, &'a Entry)> {
    st.unit
        .iter()
        .find(|(id, e)| is_one(e) && !r.units.iter().any(|u| &u.id == *id))
        .map(|(id, e)| (id.as_str(), e))
}

/// Everything there is to port now, for a unit called `name`. `r` is the scan with the units of
/// the plan, and nothing made into one.
pub(super) fn parts(r: &ScanReport, st: &State, name: &str) -> Result<Parts> {
    if r.units.iter().any(|u| u.id == name) {
        bail!("`{name}` is a unit of the scan: give the whole program a name that none has");
    }
    let others: Vec<&str> = st
        .unit
        .keys()
        .filter(|id| *id != name)
        .map(String::as_str)
        .collect();
    if !others.is_empty() {
        bail!(
            "{FILE} has {} already: the whole program is pinned as one unit before any part of it is. A part that was only pinned or parked can be dropped with `cargo riir unit forget <id> --restart` (the person decides that)",
            others.join(", ")
        );
    }
    let mut members: Vec<String> = r.units.iter().map(|u| u.id.clone()).collect();
    let mut files: BTreeSet<String> = r.units.iter().flat_map(|u| u.files.clone()).collect();
    for (_, left) in crate::plan::unread(r, &r.units) {
        members.extend(left.iter().filter(|f| !files.contains(*f)).cloned());
        files.extend(left);
    }
    if files.is_empty() {
        bail!(
            "the scan found nothing to port: write the program's files as a row of {PLAN_FILE} first"
        );
    }
    Ok(Parts {
        members,
        files: files.into_iter().collect(),
    })
}

/// Put one unit, `name`, in the place of its parts.
pub(super) fn collapse(r: &mut ScanReport, name: &str, parts: &Parts, dir: &Path) {
    let members: HashSet<&str> = parts.members.iter().map(String::as_str).collect();
    let (inside, mut outside): (Vec<Unit>, Vec<Unit>) = std::mem::take(&mut r.units)
        .into_iter()
        .partition(|u| members.contains(u.id.as_str()));
    for u in &mut outside {
        for dep in &mut u.depends_on {
            if members.contains(dep.as_str()) {
                *dep = name.to_string();
            }
        }
        u.depends_on.dedup();
    }
    // A cycle is among the parts or outside them; the advice goes with its cycle.
    let kept: Vec<bool> = r
        .cycles
        .iter()
        .map(|c| !c.iter().any(|id| members.contains(id.as_str())))
        .collect();
    let mut keep = kept.iter();
    r.cycles.retain(|_| keep.next() == Some(&true));
    let mut keep = kept.iter();
    r.cycle_advice.retain(|_| keep.next() == Some(&true));
    r.units = outside;
    r.units.push(unit(name, &parts.files, inside, dir));
}

fn unit(name: &str, files: &[String], inside: Vec<Unit>, dir: &Path) -> Unit {
    let language = files
        .iter()
        .find_map(|f| Lang::from_path(Path::new(f)))
        .map_or(crate::plan::UNKNOWN, Lang::name);
    // Files that the port deleted have no lines left to count.
    let code = files
        .iter()
        .filter_map(|f| {
            let path = dir.join(f);
            let lang = Lang::from_path(&path)?;
            Some(count_code(lang, &std::fs::read_to_string(path).ok()?))
        })
        .sum();
    let mut all = Unit {
        id: name.to_string(),
        language: language.to_string(),
        files: files.to_vec(),
        code,
        depends_on: Vec::new(),
        used_by: 0,
        wave: 0,
        tangled: false,
        score: 0,
        reasons: Vec::new(),
        types_from: Vec::new(),
        vendored: Vec::new(),
        unresolved: Vec::new(),
        certain: true,
    };
    for u in inside {
        all.vendored.extend(u.vendored);
    }
    all.vendored.sort();
    all.vendored.dedup();
    all
}

/// Make the state's whole program, if it has one, the unit that everything sees.
pub(super) fn apply(r: &mut ScanReport, st: &State, dir: &Path) -> bool {
    let Some((name, e)) = entry(st, r) else {
        return false;
    };
    let parts = Parts {
        members: e.members.clone(),
        files: e.sources.clone(),
    };
    let name = name.to_string();
    collapse(r, &name, &parts, dir);
    true
}
