//! What a run did not verify, in words short enough for the history of runs.
//!
//! The report warns at length and then is gone. `status` only has what the record keeps, and without
//! this it would call parity what the run itself refused to.

use super::DiffReport;
use super::report::some_of;
use std::path::Path;

/// The history may be committed: a file outside the project goes without the directories of this
/// machine.
fn portable(files: &[String]) -> Vec<String> {
    let short = |file: &String| {
        let path = Path::new(file);
        let name = path.file_name().filter(|_| path.is_absolute());
        name.map_or_else(|| file.clone(), |n| format!("…/{}", n.to_string_lossy()))
    };
    files.iter().map(short).collect()
}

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
            some_of(&portable(&r.changed_inputs))
        ));
    }
    if !r.uncompared_files.is_empty() {
        gaps.push(format!(
            "files were written and not compared: {}",
            some_of(&portable(&r.uncompared_files))
        ));
    }
    if r.limited > 0 {
        gaps.push(format!(
            "{} case(s) hit the same limit on both sides and were not compared: raise `timeout`",
            r.limited
        ));
    }
    gaps
}
