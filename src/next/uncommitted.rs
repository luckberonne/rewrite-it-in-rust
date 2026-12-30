//! Units that passed the gate but whose pass is only in the working tree. The next context starts
//! from git, so a pass that is not committed is lost, or worse, committed by accident with the
//! next unit's changes.

use super::state::{FILE, State, Status};
use std::path::Path;
use std::process::Command;

fn git(dir: &Path, args: &[&str]) -> Option<std::process::Output> {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()
}

/// The state as the last commit has it. `None`: not a repository, or git cannot run. An empty
/// state: the repository has no commit with the file yet.
fn committed(dir: &Path) -> Option<State> {
    let inside = git(dir, &["rev-parse", "--is-inside-work-tree"])?;
    if !inside.status.success() {
        return None;
    }
    let spec = format!("HEAD:{FILE}");
    let shown = git(dir, &["show", &spec])?;
    if !shown.status.success() {
        return Some(State::default());
    }
    // A file that does not parse is read as empty: the pass is then not proven committed.
    Some(toml::from_str(&String::from_utf8_lossy(&shown.stdout)).unwrap_or_default())
}

/// The units that passed in the working tree and did not in `HEAD`, and `riir.ported.toml` when it
/// differs from `HEAD` while something passed: the record of what was ported is lost the same way.
pub fn passed_not_committed(dir: &Path, st: &State) -> Vec<String> {
    let Some(head) = committed(dir) else {
        return Vec::new();
    };
    let mut out: Vec<String> = st
        .unit
        .iter()
        .filter(|(id, e)| e.status == Status::Passed && head.status(id) != Status::Passed)
        .map(|(id, _)| id.clone())
        .collect();
    let ported = git(dir, &["status", "--porcelain", "--", "riir.ported.toml"]);
    let any_passed = st.unit.values().any(|e| e.status == Status::Passed);
    if any_passed && ported.is_some_and(|o| o.status.success() && !o.stdout.is_empty()) {
        out.push("riir.ported.toml".to_string());
    }
    out
}

/// Every file of the project that is not committed, the state file apart: what a context that was
/// cut left behind.
pub fn all(dir: &Path) -> Vec<String> {
    let ok = |args: &[&str]| git(dir, args).filter(|o| o.status.success());
    let status = [
        "status",
        "--porcelain",
        "-uall",
        "--no-renames",
        "-z",
        "--",
        ".",
    ];
    // Git names the files from the top of the repository.
    let top = ok(&["rev-parse", "--show-prefix"])
        .map(|o| {
            String::from_utf8_lossy(&o.stdout)
                .trim_end_matches(['\n', '\r'])
                .to_string()
        })
        .unwrap_or_default();
    let Some(out) = ok(&status) else {
        return Vec::new();
    };
    String::from_utf8_lossy(&out.stdout)
        .split('\0')
        .filter_map(|l| l.get(3..))
        .map(|p| p.strip_prefix(&top).unwrap_or(p))
        // `.riir/` is what this machine measured: it is never committed.
        .filter(|p| *p != super::FILE && !p.contains("__pycache__") && !p.starts_with(".riir/"))
        .map(String::from)
        .collect()
}
