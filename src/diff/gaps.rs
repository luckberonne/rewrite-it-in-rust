//! What a run did not verify, in words short enough for the history of runs.
//!
//! The report warns at length and then is gone. `status` only has what the record keeps, and without
//! this it would call parity what the run itself refused to.

use super::DiffReport;
use super::report::some_of;

/// Every reason why a run without differences is no parity. Empty: everything was compared.
pub fn unverified(r: &DiffReport) -> Vec<String> {
    let mut gaps = Vec::new();
    if r.comparison.all_blind() {
        gaps.push("the contract hides a whole output in every case".to_string());
    }
    if r.only_exit_codes {
        gaps.push("only exit codes were compared".to_string());
    } else if r.mostly_exit_codes() && !r.nothing_compared {
        gaps.push("most matches compare only the exit code".to_string());
    }
    if !r.changed_inputs.is_empty() {
        gaps.push(format!(
            "the programs changed files that other runs read: {}",
            some_of(&r.changed_inputs)
        ));
    }
    if !r.uncompared_files.is_empty() {
        gaps.push(format!(
            "files were written and not compared: {}",
            some_of(&r.uncompared_files)
        ));
    }
    gaps
}
