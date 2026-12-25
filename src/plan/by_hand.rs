//! Units that a person wrote in the plan, for the languages whose imports the scan does not read.
//!
//! A row with a name and files that exist is a unit like any other for `next`, `unit` and `gate`.
//! What it needs is not known, so the person's order is the order, and the brief says so.

use super::merge::cells;
use super::rows::{Row, Section};
use super::{cell, code};
use crate::graph::Unresolved;
use crate::lang::Lang;
use crate::scan::{NotAnalyzed, ScanReport, Unit, count_code};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::path::{Component, Path};

/// The section of the plan where they go.
pub(super) const SECTION: &str = "### Units written by hand";
/// Files named in a sentence.
const SHOWN: usize = 6;
/// Files named in the plan, which is where a person looks for them.
const LISTED: usize = 40;

/// The language of a unit nobody could tell.
pub const UNKNOWN: &str = "unknown language";

/// Why the imports of these units are not followed.
const NOT_READ: &str = "a unit written by hand: its imports are not read";

/// Is it one of these, and not one of the scan?
pub fn is_by_hand(u: &Unit) -> bool {
    u.unresolved.iter().any(|i| i.reason == NOT_READ)
}

/// What the plan's rows add to a scan.
#[derive(Default)]
pub struct ByHand {
    pub units: Vec<Unit>,
    /// Rows that look like a unit and are none, and what to do about it.
    pub notes: Vec<String>,
}

fn unit(row: &Row, files: Vec<String>, dir: &Path) -> Unit {
    let mut code = 0;
    let mut language = None;
    for f in &files {
        let path = dir.join(f);
        let lang = Lang::from_path(&path).or_else(|| crate::shebang::sniff(&path));
        if let Some(lang) = lang {
            language = language.or(Some(lang));
            let bytes = std::fs::read(&path).unwrap_or_default();
            code += count_code(lang, &String::from_utf8_lossy(&bytes));
        }
    }
    let unresolved = files
        .iter()
        .map(|f| Unresolved {
            file: f.clone(),
            import: "whatever it needs".to_string(),
            reason: NOT_READ,
        })
        .collect();
    Unit {
        id: row.id.clone(),
        language: language.map_or(UNKNOWN, Lang::name).to_string(),
        files,
        code,
        depends_on: Vec::new(),
        used_by: 0,
        wave: 0,
        tangled: false,
        score: 0,
        reasons: Vec::new(),
        types_from: Vec::new(),
        vendored: Vec::new(),
        unresolved,
        certain: false,
    }
}

/// Is the file somewhere else than under `dir`, by its name or through a link?
fn leaves(dir: &Path, file: &str) -> bool {
    let path = Path::new(file);
    let by_name = path
        .components()
        .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir));
    let resolved = || {
        Some((
            dir.join(path).canonicalize().ok()?,
            dir.canonicalize().ok()?,
        ))
    };
    by_name || resolved().is_some_and(|(file, dir)| !file.starts_with(dir))
}

/// The units of `rows` that the scan does not have. `r` is the scan alone, and `done` knows what is
/// ported: its files may be gone.
pub fn units(r: &ScanReport, rows: &[Row], dir: &Path, done: &dyn Fn(&str) -> bool) -> ByHand {
    let mut out = ByHand::default();
    let mut ids: HashSet<&str> = r.units.iter().map(|u| u.id.as_str()).collect();
    let owner = |file: &str| r.units.iter().find(|u| u.files.iter().any(|f| f == file));
    // A driver, the frozen copy, code that a tool writes: `left_out` names files and folders.
    let left_out = |file: &String| {
        r.left_out.iter().any(|l| {
            file.strip_prefix(l.file.as_str())
                .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        })
    };
    let mut taken: HashSet<String> = HashSet::new();
    for row in rows {
        let files: Vec<String> = row
            .files
            .iter()
            .map(|f| f.trim_start_matches("./").replace('\\', "/"))
            .collect();
        if files.is_empty() || ids.contains(row.id.as_str()) {
            continue;
        }
        // A row of an older scan, for something that turned out to be no work. In its own section a
        // person says that it is.
        if !row.by_hand && files.iter().all(left_out) {
            continue;
        }
        // What is not in the project is in no commit of it, and no check reads it.
        let outside: Vec<String> = files.iter().filter(|f| leaves(dir, f)).cloned().collect();
        if !outside.is_empty() {
            out.notes.push(format!(
                "`{}` is in the plan with files outside the project ({}): a unit is made of files of the project",
                row.id,
                list(&outside)
            ));
            continue;
        }
        let done = row.ticked || done(&row.id);
        let gone: Vec<&String> = files.iter().filter(|f| !dir.join(f).is_file()).collect();
        if gone.len() == files.len() {
            // Ported and deleted, or moved: a plan keeps such rows, and a ticked one is fine.
            if !done {
                out.notes.push(format!(
                    "`{}` is in the plan, the scan has no such unit and its files do not exist ({}): correct its Files cell, or delete the row",
                    row.id,
                    list(&files)
                ));
            }
            continue;
        }
        if !gone.is_empty() {
            let gone: Vec<String> = gone.into_iter().cloned().collect();
            out.notes.push(format!(
                "`{}` is written by hand in the plan and some of its files do not exist: {}",
                row.id,
                list(&gone)
            ));
        }
        if let Some((file, other)) = files.iter().find_map(|f| Some((f, owner(f)?))) {
            if !done {
                out.notes.push(format!(
                    "`{}` is in the plan with `{file}`, which the scan has in the unit `{}`: use that name, or delete the row",
                    row.id, other.id
                ));
            }
            continue;
        }
        if let Some(file) = files.iter().find(|f| taken.contains(*f)) {
            out.notes.push(format!(
                "`{}` is written by hand in the plan with `{file}`, which another row already has: a file belongs to one unit",
                row.id
            ));
            continue;
        }
        ids.insert(&row.id);
        taken.extend(files.iter().cloned());
        let files = files.into_iter().filter(|f| dir.join(f).is_file());
        out.units.push(unit(row, files.collect(), dir));
    }
    out
}

/// `a`, `b` and 3 more
pub fn list(files: &[String]) -> String {
    first(files, SHOWN)
}

fn first(files: &[String], n: usize) -> String {
    let shown: Vec<String> = files.iter().take(n).map(|f| code(f)).collect();
    let more = files.len().saturating_sub(n);
    if more > 0 {
        format!("{} and {more} more", shown.join(", "))
    } else {
        shown.join(", ")
    }
}

/// How to write one, with files the project has.
pub fn example(files: &[String]) -> String {
    example_apart(files, &|_| false)
}

/// The same, with a name that no unit has: `taken` says which ones are.
pub fn example_apart(files: &[String], taken: &dyn Fn(&str) -> bool) -> String {
    let file = files.first().map_or("bin/convert.pl", String::as_str);
    let name = file.rsplit('/').next().unwrap_or(file);
    let stem = name.split('.').next().filter(|s| !s.is_empty());
    let stem = stem.unwrap_or("unit");
    let mut name = stem.to_string();
    let mut n = 2;
    while taken(&name) {
        name = format!("{stem}-{n}");
        n += 1;
    }
    format!("| [ ] | `{name}` | `{file}` |")
}

/// The languages of `r` that nobody orders, with their files that are in no unit. Shell scripts
/// alone are the glue of a project, not work that was missed.
pub fn unread<'a>(r: &'a ScanReport, units: &[Unit]) -> Vec<(&'a NotAnalyzed, Vec<String>)> {
    let taken: HashSet<&String> = units.iter().flat_map(|u| &u.files).collect();
    r.not_analyzed
        .iter()
        .filter(|n| r.units.iter().all(is_by_hand) || n.language != Lang::Shell.name())
        .map(|n| {
            let left = n.paths.iter().filter(|p| !taken.contains(p));
            (n, left.cloned().collect::<Vec<String>>())
        })
        .filter(|(_, left)| !left.is_empty())
        .collect()
}

/// The rows of `old` that are units written by hand, as they go in the new plan: as the person
/// wrote them, with the name and the files in code spans.
pub(super) fn kept(old: &str, r: &ScanReport, dir: &Path) -> Vec<(String, String)> {
    let mut section = Section::default();
    let rows: Vec<(Vec<&str>, Row)> = old
        .lines()
        .filter_map(|line| {
            section.see(line);
            let c = cells(line)?;
            let row = section.row(&c)?;
            Some((c, row))
        })
        .collect();
    let only: Vec<Row> = rows.iter().map(|(_, row)| row.clone()).collect();
    let found = units(r, &only, dir, &|_| false).units;
    let mut out: Vec<(String, String)> = Vec::new();
    for (c, row) in rows {
        let id = cell(&row.id);
        if !found.iter().any(|u| u.id == row.id) || out.iter().any(|(known, _)| *known == id) {
            continue;
        }
        let files: Vec<String> = row.files.iter().map(|f| cell(f)).collect();
        let mark = if row.ticked { "[x]" } else { "[ ]" };
        let mut line = format!("| {mark} | {id} | {} |", files.join("<br>"));
        for n in 3..c.len().max(6) {
            match c.get(n).copied().unwrap_or_default() {
                "" => line.push_str(" |"),
                text => {
                    let _ = write!(line, " {text} |");
                }
            }
        }
        out.push((id, line));
    }
    out
}

/// The section: what the scan did not read, how to write a unit, and the ones there are.
pub(super) fn section(md: &mut String, r: &ScanReport, rows: &[(String, String)]) {
    let unread = unread(r, &[]);
    if unread.is_empty() && rows.is_empty() {
        return;
    }
    let _ = writeln!(md, "{SECTION}\n");
    for (n, files) in &unread {
        let _ = writeln!(
            md,
            "The scan does not read the imports of {}, so it does not know its units nor their order. Its files ({}): {}.\n",
            n.language,
            n.files,
            first(files, LISTED)
        );
    }
    let paths = unread.first().map_or(&[][..], |(n, _)| &n.paths[..]);
    let _ = writeln!(
        md,
        "Write one row for each unit in this table, in the order to port them, such as {}: `cargo riir next` follows it, and `cargo riir unit` and `gate --unit` take the name. Several files go with `<br>` between them.\n",
        code(&example(paths))
    );
    let _ = writeln!(
        md,
        "| | Module | Files | Lines | Used by | Why |\n|---|---|---|---:|---:|---|"
    );
    for (_, line) in rows {
        let _ = writeln!(md, "{line}");
    }
    md.push('\n');
}
