//! `--profile FILE`: where the program spends its time, and what a port could do about it.
//!
//! The only claim made is a ceiling: if a module took no time at all, the program would run
//! `1 / (1 − share)` times as fast (Amdahl). A port never gets there, and calling across the
//! boundary costs time that this does not count.

mod attribute;
mod parse;

pub use attribute::{ModuleTime, ProfileReport, Unattributed, ceiling};
pub use parse::Unit;

use crate::scan::ScanReport;
use anyhow::{Context, Result};
use std::path::Path;

/// Reads the profile at `path` and puts it on the modules of `report`.
pub fn attach(report: &mut ScanReport, path: &Path) -> Result<()> {
    let bytes = std::fs::read(path)
        .with_context(|| format!("cannot read the profile {}", path.display()))?;
    let profile = parse::parse(&String::from_utf8_lossy(&bytes))
        .with_context(|| format!("cannot use the profile {}", path.display()))?;
    let name = path.file_name().map_or_else(
        || path.display().to_string(),
        |n| n.to_string_lossy().into_owned(),
    );
    let profiled = attribute::attribute(&profile, &report.units, &name);
    if let Some(line) = verdict_line(&profiled) {
        if profiled.attributed_share() >= 0.2 {
            report.verdict.pros.push(line);
        } else {
            report.verdict.cons.push(line);
        }
    }
    report.profile = Some(profiled);
    Ok(())
}

/// One sentence for the verdict. It changes no score.
fn verdict_line(p: &ProfileReport) -> Option<String> {
    let share = p.attributed_share();
    let most = match ceiling(share) {
        Some(c) => format!("{c:.1}×"),
        None => "no limit".to_string(),
    };
    if p.modules.is_empty() {
        return Some(format!(
            "A profile ({}) puts none of the time in modules of this plan: a port of them speeds up nothing",
            p.file
        ));
    }
    Some(format!(
        "A profile ({}) puts {:.0}% of the time in {} module(s) of this plan: porting all of them can speed the program up by {most} at most (a ceiling, not a promise)",
        p.file,
        share * 100.0,
        p.modules.len()
    ))
}
