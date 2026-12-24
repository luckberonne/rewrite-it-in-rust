//! `unit pin` at HEAD: the cases are the commit, so what the contract names must be in it as it
//! is on disk. A case edited and not committed would be pinned as it was; one that is untracked
//! or ignored would not be pinned at all, and the port could write its own.

use crate::contract;
use crate::guard::Snapshot;
use anyhow::{Result, bail};
use std::collections::HashSet;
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
    // Git refuses a path inside a submodule. The submodule itself then answers for it: it has
    // changes when any of its files does, or when it is at another commit than the project says.
    let out = path
        .ancestors()
        .take_while(|p| *p == path || (p.starts_with(dir) && *p != dir))
        .find_map(|p| {
            let out = Command::new("git")
                .arg("-C")
                .arg(dir)
                .args(["status", "--porcelain", "--ignored", "-uall"])
                .args(["--ignore-submodules=none", "--"])
                .arg(p)
                .output()
                .ok()?;
            out.status.success().then_some(out)
        })?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    Some(
        text.lines()
            .filter(|l| l.len() > 3)
            .filter(|l| !CACHES.iter().any(|c| l.contains(c)))
            .map(|l| (l.starts_with("!!"), l[3..].trim_matches('"').to_string()))
            .collect(),
    )
}

/// The files under `path` on disk, caches left out, relative to `dir`.
fn on_disk(dir: &Path, path: &Path, out: &mut Vec<String>) {
    // What a submodule has to find its repository.
    if path.file_name().is_some_and(|n| n == ".git") {
        return;
    }
    // A link is one entry of the commit, whatever it leads to.
    if path.is_file() || path.is_symlink() {
        if let Ok(rel) = path.strip_prefix(dir) {
            out.push(rel.to_string_lossy().replace('\\', "/"));
        }
        return;
    }
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    for e in entries.flatten() {
        if !CACHES.iter().any(|c| e.file_name() == *c) {
            on_disk(dir, &e.path(), out);
        }
    }
}

/// The cases must be in the commit, not only on disk. A case the commit lacks is not pinned, and
/// the port could write its own.
pub fn in_commit(dir: &Path, commit: &str) -> Result<()> {
    let base = Snapshot::open(dir, commit)?;
    let dir = &dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let mut missing = Vec::new();
    for path in named(dir) {
        let path = path.canonicalize().unwrap_or(path);
        // What is outside the project is not looked at: the gate says so.
        let Ok(rel) = path.strip_prefix(dir) else {
            continue;
        };
        let held: HashSet<String> = base
            .held(rel, true)?
            .unwrap_or_default()
            .into_iter()
            .map(|h| h.path.to_string_lossy().replace('\\', "/"))
            .collect();
        let mut here = Vec::new();
        on_disk(dir, &path, &mut here);
        missing.extend(here.into_iter().filter(|f| !held.contains(f)));
    }
    if missing.is_empty() {
        return Ok(());
    }
    bail!(
        "files named by the contract are not in commit {}: {}. They would not be pinned: commit them and pin that commit, or take them out of riir.toml",
        commit.chars().take(10).collect::<String>(),
        list(&missing)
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
            "{} named by the contract is ignored by git, so no commit has it and the cases would not be pinned: {}. Commit it (`git add -f`), or, if a command makes it on every run, take it out of `inputs` and let that command write it",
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
