//! `cargo riir next`: the next unit to port, and where a migration stands.
//!
//! Written for a coding agent that may lose its context at any moment. Everything it needs to go
//! on is in two places: the repository (code, plan) and `riir.migrate.toml`, which only this tool
//! writes. `next` picks the unit and says how to port it; `unit` moves it between states and
//! refuses steps that cannot happen; `gate --unit` is the only way to `passed`.

mod again;
mod brief;
mod interface;
mod lock;
mod pick;
mod pin_files;
mod reach;
mod repin;
mod resume;
mod state;
mod still;
mod traps;
mod uncommitted;
mod unit;
mod whole;

pub use brief::Brief;
pub(crate) use reach::Ports;
pub use reach::{NotInUse, Reach, UNUSED};
pub use state::{FILE, Note, State, Status};
pub use unit::{Action, finish_gate, pin_caveat, reach_of, run as unit, start_gate};

use crate::scan::{self, ScanOptions, ScanReport};
use anyhow::Result;
use pick::{Block, Pick, Progress};
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;
use std::process::ExitCode;

/// The plan the user edits.
pub const PLAN_FILE: &str = "RIIR_PLAN.md";

#[derive(Debug, Serialize)]
pub struct Counts {
    pub total: usize,
    pub pending: usize,
    pub pinned: usize,
    pub porting: usize,
    pub passed: usize,
    pub parked: usize,
    /// Ported outside this tool (`riir.ported.toml`, or ticked in the plan).
    pub done_elsewhere: usize,
    /// Of the passed ones, those the program was not seen to reach.
    pub not_in_use: usize,
}

#[derive(Debug, Serialize)]
pub struct Answer {
    pub project: String,
    /// What the answer is missing for lack of a file, and how to get it.
    pub missing: Vec<String>,
    pub counts: Counts,
    /// A unit is pinned or being ported: it comes before any other.
    pub in_progress: Option<String>,
    pub brief: Option<Brief>,
    /// Why nothing can be ported, when so.
    pub nothing: Vec<String>,
    pub parked: Vec<(String, String)>,
    /// What waits for the person; with `--resume`, also what they answered.
    pub questions: Vec<resume::Asked>,
    pub not_in_use: Vec<NotInUse>,
    /// `[gate] connect`, when the person has said it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub connect: Option<crate::contract::Connect>,
    /// Units whose pin a person took back, to be pinned and gated again, with the reason.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub reopened: Vec<String>,
    /// With `--resume`: the rules that are weaker than the ones a passed unit was judged by.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub weaker: Vec<String>,
    /// With `--resume`: what `git status` lists as not committed.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_committed: Vec<String>,
    /// Units that passed the gate and whose pass is not committed yet.
    pub uncommitted: Vec<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub resume: Option<resume::Resume>,
}

/// Units pinned or being ported, for the hooks. Empty when there is no state or it cannot be read.
pub fn in_flight(dir: &Path) -> Vec<String> {
    state::load(dir).map(|s| s.in_flight()).unwrap_or_default()
}

pub(crate) fn progress(st: &State, plan: Option<&str>) -> Progress {
    let mut p = Progress::default();
    p.done.extend(st.passed().map(String::from));
    p.parked = st
        .parked()
        .into_iter()
        .map(|(k, v)| (k.to_string(), v.to_string()))
        .collect();
    if let Some(text) = plan {
        for row in crate::plan::rows(text) {
            if row.ticked {
                p.ticked.insert(row.id.clone());
                p.done.insert(row.id.clone());
            }
            p.order.push(row.id);
        }
    }
    p
}

/// Units of the scan whose every file is ported and unchanged (`riir.ported.toml`). One that was
/// reopened is not done until it passes again, whatever was recorded or ticked when it passed.
pub(crate) fn mark_ported(p: &mut Progress, st: &State, r: &ScanReport, dir: &Path) {
    let files = crate::ported::finished(dir);
    for u in &r.units {
        if !u.files.is_empty() && u.files.iter().all(|f| files.contains(f)) {
            p.done.insert(u.id.clone());
        }
    }
    for (id, e) in st.unproven() {
        p.done.remove(id);
        for member in &e.members {
            p.done.remove(member);
        }
    }
}

fn missing(dir: &Path, plan: &Path, r: &ScanReport) -> Vec<String> {
    let mut out = Vec::new();
    if !plan.is_file() {
        out.push(format!(
            "no {}: units come in the scan's order. `cargo riir plan {} -o {}` writes one to edit",
            plan.display(),
            dir.display(),
            PLAN_FILE
        ));
    }
    if !dir.join(crate::contract::FILE).is_file() {
        out.push(format!(
            "no {}: the cases cannot be pinned or gated without a parity contract. `cargo riir init <the original program>` writes a first one",
            crate::contract::FILE
        ));
    }
    out.extend(crate::contract::no_original(
        &dir.join(crate::contract::FILE),
    ));
    if r.units.is_empty() && r.not_analyzed.is_empty() {
        out.push(
            "the scan found no import graph for these languages: units cannot be ordered".into(),
        );
    }
    out
}

pub(crate) fn describe(b: &Block) -> String {
    match b {
        Block::Waits(w) => format!("waits for {}", w.join(", ")),
        Block::Parked(id, why) => format!("needs {id}, which is parked ({why})"),
        Block::BigCycle(s) => s.clone(),
    }
}

/// The scan and the units a person wrote in the plan, with what to say about the rows that are none.
pub(crate) fn survey(
    dir: &Path,
    plan: Option<&str>,
    st: &State,
    all_dirs: bool,
) -> Result<(ScanReport, Vec<String>)> {
    let mut r = scan::scan(dir, &ScanOptions { all_dirs })?;
    let rows = plan.map(crate::plan::rows).unwrap_or_default();
    let passed: std::collections::HashSet<&str> = st.passed().collect();
    let found = crate::plan::units_by_hand(&r, &rows, dir, &|id| passed.contains(id));
    let mut notes = found.notes;
    notes.extend(scan::omissions(&r.left_out));
    let unread: Vec<(String, Vec<String>)> = crate::plan::unread(&r, &found.units)
        .into_iter()
        .map(|(n, left)| (n.language.clone(), left))
        .collect();
    r.units.extend(found.units);
    if let Some(name) = whole::apply(&mut r, st, dir) {
        let left = whole::left_out(&r, name);
        if !left.is_empty() {
            notes.push(format!(
                "not part of `{name}`, so left out of it, not ported and not done: {}",
                crate::plan::file_list(&left)
            ));
        }
    }
    // A row of the plan must not be proposed under a name that a unit, or a part of one, has.
    let named = |id: &str| {
        r.units.iter().any(|u| u.id == id)
            || st.unit.contains_key(id)
            || st.unit.values().any(|e| e.members.iter().any(|m| m == id))
    };
    let taken: std::collections::HashSet<&String> = r.units.iter().flat_map(|u| &u.files).collect();
    for (language, mut left) in unread {
        left.retain(|f| !taken.contains(f));
        if left.is_empty() {
            continue;
        }
        notes.push(format!(
            "the scan does not read the imports of {}, so these files are in no unit: {}. Write each unit as a row of {PLAN_FILE}, in the order to port them, such as {}",
            language,
            crate::plan::file_list(&left),
            crate::plan::example_apart(&left, &named)
        ));
    }
    Ok((r, notes))
}

/// The contract runs a program, and what is to be ported now (`ids`) is another part of it: the
/// cases judge that part only as far as the program shows it, and `new` would have to be the rest.
pub(crate) fn runs_the_program(dir: &Path, r: &ScanReport, ids: &[String]) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(crate::contract::FILE)).ok()?;
    let contract = crate::contract::raw(&text).ok()?;
    let old = contract.diff.old?;
    let named = scan::named_files(dir, &old);
    let of = |file: &String| r.units.iter().find(|u| u.files.contains(file));
    let units: Vec<&scan::Unit> = named.iter().filter_map(of).collect();
    let first = units.first()?;
    if units.iter().any(|u| ids.contains(&u.id)) {
        return None;
    }
    // A driver that somebody wrote: it imports the unit, and is no part of the original.
    let original = contract.gate.original.map(|o| dir.join(o));
    let apart = |u: &scan::Unit| {
        let outside = |o: &std::path::PathBuf| !u.files.iter().any(|f| dir.join(f).starts_with(o));
        original.as_ref().is_some_and(outside) && u.depends_on.iter().any(|d| ids.contains(d))
    };
    if units.iter().any(|u| apart(u)) {
        return None;
    }
    Some(format!(
        "`old` in {} runs {}, not {}. That is right if it only calls this unit. If it is the program: to judge one unit, `old` and `new` have to call it alone (`cargo riir driver` prints a program for that); to port the program as one, `cargo riir unit pin <name> --whole`",
        crate::contract::FILE,
        first.id,
        ids.join(", ")
    ))
}

/// A whole program is not split: the size that says so is of a unit.
fn whole_brief(mut b: brief::Brief, st: &state::State) -> brief::Brief {
    if st.unit.get(&b.unit).is_some_and(whole::is_one) {
        b.whole = true;
        b.split_first = false;
        b.modules.clear();
    }
    b
}

/// Does the unit wait for an answer of the person?
pub fn waits_for_an_answer(dir: &Path, id: &str) -> bool {
    state::load(dir).is_ok_and(|s| s.waits_for_an_answer(id))
}

/// Ask: which unit now, and why none. `all_dirs` is the scan's flag.
pub fn answer(
    path: &Path,
    plan: Option<&Path>,
    all_dirs: bool,
    want_resume: bool,
) -> Result<Answer> {
    let dir = path;
    let st = state::load(dir)?;
    let plan_path = plan.map_or_else(|| dir.join(PLAN_FILE), Path::to_path_buf);
    let plan_text = std::fs::read_to_string(&plan_path).ok();
    let (r, by_hand) = survey(path, plan_text.as_deref(), &st, all_dirs)?;
    let mut p = progress(&st, plan_text.as_deref());
    mark_ported(&mut p, &st, &r, dir);
    let mut groups = pick::groups(&r);
    let empty: HashSet<String> = groups
        .iter()
        .filter(|g| g.has_no_code() && !st.unit.contains_key(&g.lead))
        .map(|g| g.lead.clone())
        .collect();
    groups.retain(|g| !empty.contains(&g.lead));
    for g in &empty {
        p.done.insert(g.clone());
    }
    let mut notes = missing(dir, &plan_path, &r);
    notes.extend(by_hand);
    let (mut counts, current) = resume::count(&st, &groups, &p);
    counts.done_elsewhere = counts.done_elsewhere.min(counts.total);
    let not_in_use = reach::not_in_use(dir, &st, &r);
    counts.not_in_use = not_in_use.len();
    let done = |id: &str| p.done.contains(id);
    let (brief, nothing, in_progress) = match current {
        Some((idx, status)) => {
            let g = groups.get(idx);
            let b = g.map(|g| brief::build(&r, dir, g, status, &done, Vec::new()));
            (b, Vec::new(), Some(groups[idx].lead.clone()))
        }
        None => match pick::pick(groups, &p) {
            Pick::Ready { group, then } => {
                let b = brief::build(&r, dir, &group, Status::Pending, &done, then);
                (Some(b), Vec::new(), None)
            }
            Pick::Nothing {
                done,
                total,
                blocks,
            } => (
                None,
                nothing(done, total, &blocks, &r, not_in_use.len()),
                None,
            ),
        },
    };
    let brief = brief.map(|b| whole_brief(b, &st));
    for (id, _) in st.unit.iter().filter(|(id, _)| {
        !matches!(st.status(id), Status::Passed | Status::Parked)
            && !r.units.iter().any(|u| &u.id == *id)
            && !r.cycles.iter().flatten().any(|c| c == *id)
    }) {
        notes.push(format!(
            "{id} is in {FILE} but the scan no longer finds it (renamed or split?): `cargo riir unit forget {id}`"
        ));
    }
    if let Some(b) = brief.as_ref().filter(|b| b.status == Status::Pending) {
        let ids: Vec<String> = r
            .cycles
            .iter()
            .find(|c| c.contains(&b.unit))
            .cloned()
            .unwrap_or_else(|| vec![b.unit.clone()]);
        notes.extend(runs_the_program(dir, &r, &ids));
    }
    let uncommitted = uncommitted::passed_not_committed(dir, &st);
    let resume = want_resume.then(|| resume::build(&st, in_progress.as_deref()));
    let weaker = match want_resume {
        true => repin::weaker(dir, &st, in_progress.as_deref()),
        false => Vec::new(),
    };
    Ok(Answer {
        project: r.project.clone(),
        missing: notes,
        counts,
        in_progress,
        brief,
        nothing,
        not_in_use,
        reopened: st
            .reopened()
            .map(|(id, e)| {
                let why = e.reopened.last().map_or("", |r| r.reason.as_str());
                format!("{id} ({why})")
            })
            .collect(),
        weaker,
        connect: crate::contract::connect(dir),
        not_committed: if want_resume {
            uncommitted::all(dir)
        } else {
            Vec::new()
        },
        parked: p
            .parked
            .iter()
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect(),
        questions: resume::asked(&st, want_resume),
        uncommitted,
        resume,
    })
}

fn nothing(
    done: usize,
    total: usize,
    blocks: &[(String, Block)],
    r: &ScanReport,
    unused: usize,
) -> Vec<String> {
    if total == 0 {
        return vec![
            "There are no units to port: the scan found no module of a language it can order."
                .into(),
        ];
    }
    let mut out = Vec::new();
    if done == total {
        out.push(if unused > 0 {
            format!(
                "All {total} units are ported, but {unused} of them are not in use yet (above): the program still runs the original there."
            )
        } else if crate::plan::unread(r, &r.units).is_empty() {
            match total {
                1 => "The one unit is ported. Nothing is left in this plan.".to_string(),
                _ => format!("All {total} units are ported. Nothing is left in this plan."),
            }
        } else {
            format!("All {total} units are ported, but not all of the project is in a unit: see the files named above.")
        });
        return out;
    }
    out.push(format!(
        "Nothing can be ported now ({done} of {total} units done)."
    ));
    for (lead, b) in blocks.iter().take(6) {
        out.push(format!("{lead} {}", describe(b)));
    }
    if blocks.len() > 6 {
        out.push(format!("…and {} more", blocks.len() - 6));
    }
    if r.unresolved.imports > 0 {
        out.push("Some imports could not be followed: a unit may wait on one nobody sees (`cargo riir plan` lists them).".into());
    }
    out
}

/// The units that passed and are not in use, for `plan`.
pub fn unused_in(dir: &Path, plan: Option<&str>) -> Vec<NotInUse> {
    let Ok(st) = state::load(dir) else {
        return Vec::new();
    };
    if st.passed().next().is_none() {
        return Vec::new();
    }
    survey(dir, plan, &st, false)
        .map(|(r, _)| reach::not_in_use(dir, &st, &r))
        .unwrap_or_default()
}

/// What `next --resume` prints.
pub(crate) fn resume_text(root: &Path) -> Result<String> {
    Ok(resume::text(&answer(root, None, false, true)?))
}

/// `cargo riir next`.
pub fn run(
    path: &Path,
    plan: Option<&Path>,
    all_dirs: bool,
    json: bool,
    want_resume: bool,
) -> Result<ExitCode> {
    let a = answer(path, plan, all_dirs, want_resume)?;
    if json {
        println!("{}", serde_json::to_string_pretty(&a)?);
    } else {
        print!("{}", resume::text(&a));
    }
    Ok(ExitCode::SUCCESS)
}
