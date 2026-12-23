//! "Where the time goes": the profile, module by module, with what a port could gain at most.

use super::{PlanOptions, cell, code};
use crate::profile::ProfileReport;
use crate::scan::ScanReport;
use std::fmt::Write as _;

fn amount(p: &ProfileReport, weight: f64) -> String {
    match p.unit {
        crate::profile::Unit::Seconds => format!("{weight:.2} s"),
        crate::profile::Unit::Samples => format!("{weight:.0} samples"),
    }
}

fn percent(share: f64) -> String {
    if share > 0.0 && share < 0.001 {
        "<0.1%".to_string()
    } else {
        format!("{:.1}%", share * 100.0)
    }
}

fn times(ceiling: Option<f64>) -> String {
    match ceiling {
        Some(c) if c >= 1000.0 => "over 1,000×".to_string(),
        Some(c) => format!("{c:.2}×"),
        None => "no limit".to_string(),
    }
}

pub(super) fn section(md: &mut String, r: &ScanReport, opts: &PlanOptions) {
    let Some(p) = &r.profile else {
        return;
    };
    let wave = |id: &str| r.units.iter().find(|u| u.id == id).map_or(0, |u| u.wave);
    let _ = writeln!(md, "## Where the time goes\n");
    let _ = writeln!(
        md,
        "From the profile `{}`: {} in all. A module's time is what the profile puts in frames of its own files, \
not in what they call. **Ceiling**: the most the whole program could speed up if that module took no \
time at all, 1 / (1 − share). A port is slower than that, and crossing the boundary costs time that \
this does not count.\n",
        p.file,
        amount(p, p.total)
    );
    let limit = if opts.per_wave == 0 {
        usize::MAX
    } else {
        opts.per_wave
    };
    if p.modules.is_empty() {
        let _ = writeln!(md, "No module of this plan has time in the profile.\n");
    } else {
        let _ = writeln!(
            md,
            "| Module | Wave | Time | Share | Ceiling |\n|---|---:|---:|---:|---:|"
        );
        for m in p.modules.iter().take(limit) {
            let _ = writeln!(
                md,
                "| {} | {} | {} | {} | {} |",
                cell(&m.id),
                wave(&m.id),
                amount(p, m.weight),
                percent(m.share),
                times(m.ceiling)
            );
        }
        if p.modules.len() > limit {
            let _ = writeln!(
                md,
                "\n…and {} more modules with time.",
                p.modules.len() - limit
            );
        }
        let _ = writeln!(
            md,
            "\nAll the modules above together: {} of the time, a ceiling of {}.\n",
            percent(p.attributed_share()),
            times(crate::profile::ceiling(p.attributed_share()))
        );
    }
    for lost in &p.unattributed {
        let names: Vec<String> = lost.examples.iter().map(|e| code(e)).collect();
        let _ = writeln!(
            md,
            "- Not on a module: {} ({}), because {}. Largest: {}.",
            percent(lost.share),
            amount(p, lost.weight),
            lost.why,
            names.join(", ")
        );
    }
    if p.unreadable_lines > 0 {
        let _ = writeln!(
            md,
            "- {} line(s) of the profile could not be read: their time is in no number above.",
            p.unreadable_lines
        );
    }
    md.push('\n');
}
