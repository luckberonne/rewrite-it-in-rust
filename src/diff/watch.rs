//! Files the programs wrote where nobody compares them.
//!
//! A port that prints the right text and writes the wrong file looks perfect. `diff` can't follow
//! every write of a program, but it can look around: what is new or changed where the commands run
//! and next to their inputs once all the cases are done.

use super::exec::at;
use super::files::FileRules;
use super::tree::show_path;
use super::{CaseSpec, DiffOptions};
use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Size and date of a file. Nothing for a directory, whose date changes with its contents.
type Stamp = Option<(u64, SystemTime)>;

pub(super) struct Watch<'a> {
    rules: &'a FileRules,
    /// By their real path, like `Dir::at`.
    inputs: BTreeSet<PathBuf>,
    dirs: Vec<Dir>,
}

struct Dir {
    /// As reports name it.
    name: PathBuf,
    at: PathBuf,
    before: BTreeMap<OsString, Stamp>,
    /// Holds inputs: what appears here may be one of them the next time.
    holds_inputs: bool,
}

impl<'a> Watch<'a> {
    pub(super) fn new(opts: &'a DiffOptions, cases: &[CaseSpec]) -> Self {
        // An empty path is not a directory anywhere.
        let here = |path: &Path| at(opts.dir.as_deref(), &Path::new(".").join(path));
        let real = |path: &Path| std::fs::canonicalize(here(path)).ok();
        let inputs = || cases.iter().flat_map(|c| c.input.iter().chain(&c.stdin));
        let parents = inputs().filter_map(|p| p.parent());
        let mut seen = BTreeSet::new();
        let mut dirs = Vec::new();
        let project = real(Path::new(""));
        for name in std::iter::once(Path::new("")).chain(parents) {
            if let Some(at) = real(name).filter(|at| seen.insert(at.clone())) {
                // `--inputs` gives full paths, and reports and the history go to other machines.
                let inside = project.as_ref().filter(|_| name.is_absolute());
                let inside = inside.and_then(|p| at.strip_prefix(p).ok());
                dirs.push(Dir {
                    name: inside.unwrap_or(name).to_path_buf(),
                    before: list(&at),
                    holds_inputs: false,
                    at,
                });
            }
        }
        let parents: BTreeSet<PathBuf> = cases
            .iter()
            .flat_map(|c| c.input.iter().chain(&c.stdin))
            .filter_map(|p| p.parent().and_then(real))
            .collect();
        for dir in &mut dirs {
            dir.holds_inputs = parents.contains(&dir.at);
        }
        Watch {
            rules: &opts.files,
            inputs: inputs().filter_map(|p| real(p)).collect(),
            dirs,
        }
    }

    /// What is new or has changed since, except what the contract ignores.
    pub(super) fn changes(&self) -> Changes {
        let mut changes = Changes::default();
        for dir in &self.dirs {
            for (name, stamp) in list(&dir.at) {
                let path = dir.name.join(&name);
                if dir.before.get(&name) == Some(&stamp) {
                    continue;
                }
                if self.inputs.contains(&dir.at.join(&name)) {
                    changes.inputs.push(show_path(&path));
                } else if !self.ignored(&path, stamp.is_none()) {
                    if dir.holds_inputs && !dir.before.contains_key(&name) {
                        changes.new_beside_inputs.push(show_path(&path));
                    }
                    changes.files.push(show_path(&path));
                }
            }
        }
        changes
    }

    fn ignored(&self, path: &Path, is_dir: bool) -> bool {
        let ignore = &self.rules.ignore;
        path.is_relative() && ignore.iter().any(|i| i.matches(path, is_dir))
    }
}

/// What changed on disk while the programs ran.
#[derive(Default)]
pub(super) struct Changes {
    /// Inputs of the cases.
    pub(super) inputs: Vec<String>,
    /// Anything else.
    pub(super) files: Vec<String>,
    /// Those of `files` that are new where inputs are.
    pub(super) new_beside_inputs: Vec<String>,
}

/// Left by interpreters and build tools, not by the programs.
pub(super) const CACHES: [&str; 3] = ["__pycache__", "node_modules", "target"];

/// The entries of a directory, without hidden files and caches.
fn list(dir: &Path) -> BTreeMap<OsString, Stamp> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|e| {
            let name = e.file_name();
            let text = name.to_string_lossy();
            if text.starts_with('.') || CACHES.contains(&&*text) {
                return None;
            }
            let meta = e.metadata().ok()?;
            let stamp = if meta.is_dir() {
                None
            } else {
                Some((
                    meta.len(),
                    meta.modified().unwrap_or(SystemTime::UNIX_EPOCH),
                ))
            };
            Some((name, stamp))
        })
        .collect()
}
