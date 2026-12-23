//! "What changes": the git history of the modules, as counts.

use super::cell;
use crate::history::HistoryReport;
use crate::scan::ScanReport;
use crate::ui::thousands;
use std::fmt::Write as _;

fn coverage(h: &HistoryReport) -> String {
    let span = match (&h.from, &h.to) {
        (Some(a), Some(b)) if a != b => format!(", from {a} to {b}"),
        (Some(a), _) => format!(", all on {a}"),
        _ => String::new(),
    };
    let mut text = format!(
        "Counted {} commit{} of this folder{span}",
        thousands(h.commits),
        if h.commits == 1 { "" } else { "s" }
    );
    if h.bulk_commits > 0 {
        let _ = write!(
            text,
            ", leaving out {} that touched over 50 files each",
            thousands(h.bulk_commits)
        );
    }
    text.push('.');
    if h.complete {
        text.push_str(" That is the whole history.");
    }
    for limit in &h.limits {
        let _ = write!(text, " Not all of it: {limit}.");
    }
    text
}

fn hot(md: &mut String, r: &ScanReport, h: &HistoryReport) {
    if h.hot.is_empty() {
        return;
    }
    let wave = |id: &str| r.units.iter().find(|u| u.id == id).map(|u| u.wave);
    let _ = writeln!(md, "### Files that change most\n");
    let _ = writeln!(
        md,
        "| File | Commits | Module | Wave |\n|---|---:|---|---:|"
    );
    for f in &h.hot {
        let _ = writeln!(
            md,
            "| {} | {} | {} | {} |",
            cell(&f.file),
            f.commits,
            cell(&f.module),
            wave(&f.module).map_or_else(String::new, |w| w.to_string())
        );
    }
    let _ = writeln!(
        md,
        "\nThe count says how often a file was touched, not why. Files touched often are where a branch that ports them has the most chance of meeting other changes.\n"
    );
}

fn together(md: &mut String, h: &HistoryReport) {
    if h.together.is_empty() {
        return;
    }
    let _ = writeln!(
        md,
        "### Files that change together without importing each other\n"
    );
    let _ = writeln!(
        md,
        "| File | And | Commits with both | Commits of the first | Commits of the second |\n|---|---|---:|---:|---:|"
    );
    for t in &h.together {
        let _ = writeln!(
            md,
            "| {} | {} | {} | {} | {} |",
            cell(&t.a),
            cell(&t.b),
            t.commits,
            t.commits_a,
            t.commits_b
        );
    }
    let _ = writeln!(
        md,
        "\nThe modules of each pair do not import one another, and at least half of the commits of the one touched less also touch the other. \
That is all the counts say: the link may be a shared format, a copy of the same code, or only habit. Read both files before deciding they go in the same PR.\n"
    );
}

pub(super) fn section(md: &mut String, r: &ScanReport) {
    let Some(h) = &r.history else {
        return;
    };
    let _ = writeln!(md, "## What changes (git history)\n");
    if let Some(why) = &h.unavailable {
        let _ = writeln!(md, "No history was read: {why}.\n");
        return;
    }
    let _ = writeln!(md, "{}\n", coverage(h));
    if h.hot.is_empty() && h.together.is_empty() {
        let _ = writeln!(
            md,
            "No file of the modules above was touched by two commits{}, so there is nothing to rank.\n",
            if h.complete { "" } else { " in what was read" }
        );
        return;
    }
    hot(md, r, h);
    together(md, h);
    let _ = writeln!(
        md,
        "Only files that are still in a module are counted; the history of a file before it was renamed or moved is not followed.\n"
    );
}
