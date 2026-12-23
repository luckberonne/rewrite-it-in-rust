//! `plan --history`: which files change most, and which change together without importing each
//! other, from the commits of the local git repository.
//!
//! Only counts are reported: commits that touched a file, commits that touched two files. Nothing
//! here says why two files change together, nor that either causes the other.

mod count;
mod log;

pub use count::{Hot, Together, analyze};
pub use log::{Commit, Log, Missing, read};

use crate::scan::ScanReport;
use serde::Serialize;
use std::path::Path;

/// What the history says about the modules of a scan.
#[derive(Debug, Clone, Serialize, Default)]
pub struct HistoryReport {
    /// Why there is nothing to report (no git, no commits), or `None` when there is.
    pub unavailable: Option<String>,
    /// Commits counted.
    pub commits: usize,
    /// Dates (UTC, `YYYY-MM-DD`) of the oldest and the newest commit counted.
    pub from: Option<String>,
    pub to: Option<String>,
    /// All the commits of the repository were read.
    pub complete: bool,
    /// Why not, when it is not complete: the clone is shallow, the cap on commits, the time limit.
    pub limits: Vec<String>,
    /// Commits that touched so many files that they say nothing about what changes together
    /// (formatting, renames, vendoring). They are in no count.
    pub bulk_commits: usize,
    pub hot: Vec<Hot>,
    pub together: Vec<Together>,
}

/// Reads the history under `dir` and puts it on `report`. Whatever goes wrong is said in the
/// report: a plan is still written.
pub fn attach(report: &mut ScanReport, dir: &Path) {
    let history = match read(dir) {
        Ok(log) => analyze(&log, &report.units),
        Err(missing) => HistoryReport {
            unavailable: Some(missing.to_string()),
            ..HistoryReport::default()
        },
    };
    report.history = Some(history);
}
