//! What is in a fixture now and was not at the base. It is read from the disk, as the copy made
//! for a run is; only what the base's own `.gitignore` files leave out is passed over, since the
//! ones on disk and git's local excludes are anybody's to write.

use crate::guard::git::Snapshot;
use anyhow::{Context, Result};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};

/// The `.gitignore` files of the base, read once each.
pub(super) struct Ignored<'a> {
    base: &'a Snapshot,
    /// By folder of the repository: `""` for its top, else ending in `/`.
    read: HashMap<String, Option<Gitignore>>,
}

impl<'a> Ignored<'a> {
    pub(super) fn new(base: &'a Snapshot) -> Self {
        Self {
            base,
            read: HashMap::new(),
        }
    }

    fn rules(&mut self, folder: &str) -> Result<Option<&Gitignore>> {
        if !self.read.contains_key(folder) {
            let held = self.base.read_spot(&format!("{folder}.gitignore"))?;
            let rules = match held {
                Some(bytes) => {
                    let mut rules = GitignoreBuilder::new("");
                    for line in String::from_utf8_lossy(&bytes).lines() {
                        // git passes over a line that it cannot read too.
                        let _ = rules.add_line(None, line);
                    }
                    Some(rules.build().context("in a .gitignore of the base")?)
                }
                None => None,
            };
            self.read.insert(folder.to_string(), rules);
        }
        Ok(self.read.get(folder).and_then(Option::as_ref))
    }

    /// Whether the base ignored a file at `spot`, a path of the repository. The nearest file
    /// that says anything about it decides.
    fn has(&mut self, spot: &str) -> Result<bool> {
        let mut end = spot.rfind('/').map_or(0, |i| i + 1);
        loop {
            let (folder, rest) = spot.split_at(end);
            if let Some(rules) = self.rules(folder)? {
                let found = rules.matched_path_or_any_parents(rest, false);
                if !found.is_none() {
                    return Ok(found.is_ignore());
                }
            }
            if end == 0 {
                return Ok(false);
            }
            end = folder[..end - 1].rfind('/').map_or(0, |i| i + 1);
        }
    }
}

/// The files and links under `root`, relative to `dir`, that the base did not have there.
pub(super) fn below(
    base: &Snapshot,
    dir: &Path,
    root: &Path,
    ignored: &mut Ignored,
) -> Result<Vec<PathBuf>> {
    let had: BTreeSet<PathBuf> = base
        .held(root, true)?
        .unwrap_or_default()
        .into_iter()
        .map(|held| held.path)
        .collect();
    let mut out = Vec::new();
    let mut left = vec![root.to_path_buf()];
    while let Some(folder) = left.pop() {
        // Gone, or a link now: both are said by the comparison of what the base had.
        if dir.join(&folder).is_symlink() {
            continue;
        }
        let Ok(entries) = std::fs::read_dir(dir.join(&folder)) else {
            continue;
        };
        for entry in entries {
            let entry = entry?;
            let path = folder.join(entry.file_name());
            if entry.file_type()?.is_dir() {
                if entry.file_name() != ".git" {
                    left.push(path);
                }
                continue;
            }
            if entry.file_name() == ".git" || had.contains(&path) {
                continue;
            }
            let spot = base.spot(&path);
            if !spot.map_or(Ok(false), |s| ignored.has(&s))? {
                out.push(path);
            }
        }
    }
    out.sort();
    Ok(out)
}
