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

/// The entry of the state that is a whole program. It is told by its own shape: a unit of the
/// same name, a new file or a row of the plan, does not make it something else.
pub(super) fn entry(st: &State) -> Option<(&str, &Entry)> {
    st.unit
        .iter()
        .find(|(_, e)| is_one(e))
        .map(|(id, e)| (id.as_str(), e))
}

/// What there is to port now under `paths` (all of it, with none), for a unit called `name`. `r`
/// is the scan with the units of the plan, and nothing made into one.
pub(super) fn parts(r: &ScanReport, st: &State, name: &str, paths: &[String]) -> Result<Parts> {
    let entry = st.unit.get(name);
    if entry.is_some_and(|e| !is_one(e)) {
        bail!(
            "{FILE} has a unit `{name}` already, which is not the whole program: give the whole program another name"
        );
    }
    if entry.is_none() && r.units.iter().any(|u| u.id == name) {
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
    let under = Under::new(paths);
    let mut members = Vec::new();
    let mut files = BTreeSet::new();
    for u in &r.units {
        match u.files.iter().filter(|f| under.has(f)).count() {
            0 => {}
            n if n == u.files.len() => {
                members.push(u.id.clone());
                files.extend(u.files.iter().cloned());
            }
            _ => bail!(
                "the unit `{}` is ported whole and has files both under those paths and outside them: {}",
                u.id,
                u.files.join(", ")
            ),
        }
    }
    for (_, left) in crate::plan::unread(r, &r.units) {
        for file in left.into_iter().filter(|f| under.has(f)) {
            if files.insert(file.clone()) {
                members.push(file);
            }
        }
    }
    if let Some(path) = under.0.iter().find(|p| !files.iter().any(|f| within(f, p))) {
        bail!("the scan has no file to port under `{path}`");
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

/// For `unit pin id`: what the unit is made of when it is the whole program, and what was left
/// out of it just now. With `--whole` (`paths` is `Some`) `r` becomes the one unit; without it,
/// the entry of the state says, as after a `reopen`.
pub(super) fn to_pin(
    r: &mut ScanReport,
    st: &State,
    id: &str,
    paths: Option<&[String]>,
    dir: &Path,
) -> Result<(Option<Parts>, Vec<String>)> {
    let Some(paths) = paths else {
        let of_entry = entry(st).filter(|(name, _)| *name == id);
        let parts = of_entry.map(|(_, e)| Parts {
            members: e.members.clone(),
            files: e.sources.clone(),
        });
        return Ok((parts, Vec::new()));
    };
    let all = parts(r, st, id, paths)?;
    collapse(r, id, &all, dir);
    let left = left_out(r, id);
    Ok((Some(all), left))
}

/// The files that the scan has and the unit `name` does not: after `collapse`, or `apply`.
pub(super) fn left_out(r: &ScanReport, name: &str) -> Vec<String> {
    let of_it: HashSet<&String> = r
        .units
        .iter()
        .filter(|u| u.id == name)
        .flat_map(|u| &u.files)
        .collect();
    let others = r.units.iter().filter(|u| u.id != name);
    let mut left: BTreeSet<String> = others.flat_map(|u| u.files.iter().cloned()).collect();
    for (_, files) in crate::plan::unread(r, &r.units) {
        left.extend(files);
    }
    let tools = r.left_out.iter().filter(|l| crate::scan::is_tool(l));
    left.extend(tools.map(|l| l.file.clone()));
    left.into_iter().filter(|f| !of_it.contains(f)).collect()
}

fn within(file: &str, path: &str) -> bool {
    file.strip_prefix(path)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The paths that limit the whole, as the scan writes paths; none for all of the project.
struct Under(Vec<String>);

impl Under {
    fn new(paths: &[String]) -> Self {
        let clean = |p: &String| {
            let p = p.replace('\\', "/");
            let p = p.trim_start_matches("./").trim_end_matches('/');
            p.to_string()
        };
        let paths: Vec<String> = paths.iter().map(clean).collect();
        if paths.iter().any(|p| p.is_empty() || p == ".") {
            return Self(Vec::new());
        }
        Self(paths)
    }

    fn has(&self, file: &str) -> bool {
        self.0.is_empty() || self.0.iter().any(|p| within(file, p))
    }
}

/// Put one unit, `name`, in the place of its parts.
pub(super) fn collapse(r: &mut ScanReport, name: &str, parts: &Parts, dir: &Path) {
    let members: HashSet<&str> = parts.members.iter().map(String::as_str).collect();
    let of_whole: HashSet<&String> = parts.files.iter().collect();
    let mut used: HashSet<String> = r.units.iter().map(|u| u.id.clone()).collect();
    used.extend(parts.members.iter().cloned());
    used.insert(name.to_string());
    let (mut inside, mut outside, mut renamed) = (Vec::new(), Vec::new(), None);
    for mut u in std::mem::take(&mut r.units) {
        // A unit is part of the whole only with no file of its own: what was left out, or came
        // later, is not ported because a unit of the whole, or the whole itself, has its name.
        let clashes = u.id == name || members.contains(u.id.as_str());
        if clashes && u.files.iter().all(|f| of_whole.contains(f)) {
            inside.push(u);
            continue;
        }
        if clashes {
            let new = free(&u.id, &used);
            used.insert(new.clone());
            if u.id == name {
                renamed = Some(new.clone());
            }
            u.id = new;
        }
        outside.push(u);
    }
    for u in &mut outside {
        for dep in &mut u.depends_on {
            if members.contains(dep.as_str()) {
                *dep = name.to_string();
            } else if let Some(new) = renamed.as_ref().filter(|_| dep == name) {
                dep.clone_from(new);
            }
        }
        u.depends_on.dedup();
    }
    // A cycle is among the parts or outside them; the advice goes with its cycle.
    let kept: Vec<bool> = r
        .cycles
        .iter()
        .map(|c| {
            !c.iter()
                .any(|id| members.contains(id.as_str()) || id == name)
        })
        .collect();
    let mut keep = kept.iter();
    r.cycles.retain(|_| keep.next() == Some(&true));
    let mut keep = kept.iter();
    r.cycle_advice.retain(|_| keep.next() == Some(&true));
    r.units = outside;
    r.units.push(unit(name, &parts.files, inside, dir));
}

/// A name for a unit that has one of the whole's and is not part of it.
fn free(id: &str, used: &HashSet<String>) -> String {
    let mut new = format!("{id}-left-out");
    let mut n = 2;
    while used.contains(&new) {
        new = format!("{id}-left-out-{n}");
        n += 1;
    }
    new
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

/// Make the state's whole program, if it has one, the unit that everything sees. Returns its name.
pub(super) fn apply<'a>(r: &mut ScanReport, st: &'a State, dir: &Path) -> Option<&'a str> {
    let (name, e) = entry(st)?;
    let parts = Parts {
        members: e.members.clone(),
        files: e.sources.clone(),
    };
    collapse(r, name, &parts, dir);
    Some(name)
}
