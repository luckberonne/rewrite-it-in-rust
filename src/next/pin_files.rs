//! `unit pin` at HEAD: the cases are the commit, so what the contract names must be in it as it
//! is on disk. A case edited and not committed would be pinned as it was; one that is untracked
//! or ignored would not be pinned at all, and the port could write its own.

use crate::contract;
use anyhow::{Result, bail};
use std::path::{Path, PathBuf};
use std::process::Command;

/// Folders that tools fill by themselves: not cases.
const CACHES: &[&str] = &[
    "__pycache__",
    ".pytest_cache",
    ".mypy_cache",
    "node_modules",
];

/// What the contract names besides itself: the corpus, the recording, the known failures, the
/// originals' files the recording leans on, the fixture. Only what exists: a path that a
/// generator or `before` makes on each run is not in any commit, and is not a case to pin.
fn named(dir: &Path) -> Vec<PathBuf> {
    let Ok(opts) = contract::load(&dir.join(contract::FILE)) else {
        return Vec::new();
    };
    let base = opts.dir.clone().unwrap_or_else(|| dir.to_path_buf());
    let mut paths: Vec<PathBuf> = opts.inputs.clone();
    paths.extend(opts.old_recorded.clone());
    paths.extend(opts.old_sources.clone());
    paths.extend(opts.fixture.clone());
    paths.push(
        opts.known
            .file
            .clone()
            .unwrap_or_else(|| "riir-known.toml".into()),
    );
    paths
        .into_iter()
        .map(|p| if p.is_absolute() { p } else { base.join(p) })
        .filter(|p| p.exists())
        .collect()
}

/// `git status` lines of `path`: `(ignored, text)`, caches left out. `None` when git cannot say.
fn status(dir: &Path, path: &Path) -> Option<Vec<(bool, String)>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["status", "--porcelain", "--ignored", "-uall", "--"])
        .arg(path)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    Some(
        text.lines()
            .filter(|l| l.len() > 3)
            .filter(|l| !CACHES.iter().any(|c| l.contains(c)))
            .map(|l| (l.starts_with("!!"), l[3..].trim_matches('"').to_string()))
            .collect(),
    )
}

/// Refuse a pin while a file of the contract differs from the commit, naming the files.
pub fn check(dir: &Path) -> Result<()> {
    let (mut dirty, mut ignored) = (Vec::new(), Vec::new());
    for path in named(dir) {
        for (is_ignored, line) in status(dir, &path).unwrap_or_default() {
            if is_ignored {
                ignored.push(line);
            } else {
                dirty.push(line);
            }
        }
    }
    if !dirty.is_empty() {
        bail!(
            "{} named by the contract has uncommitted or untracked changes: {}. Commit the cases first, the pin is the commit",
            if dirty.len() == 1 { "a file" } else { "files" },
            list(&dirty)
        );
    }
    if !ignored.is_empty() {
        bail!(
            "{} named by the contract is ignored by git, so no commit has it and the cases would not be pinned: {}. Stop ignoring it (`git add -f`), or take it out of riir.toml",
            if ignored.len() == 1 {
                "a file"
            } else {
                "files"
            },
            list(&ignored)
        );
    }
    Ok(())
}

fn list(files: &[String]) -> String {
    let shown: Vec<&str> = files.iter().take(5).map(String::as_str).collect();
    let more = files.len().saturating_sub(shown.len());
    let tail = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    format!("{}{tail}", shown.join(", "))
}
