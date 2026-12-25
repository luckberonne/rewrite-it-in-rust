//! `inputs_read_only = true`: the contract's word that the programs only read their inputs, which
//! lets cases that share one run together. The tool then writes none of them: no run puts one back.
//! It only looks, before the first program and after the last one. A change means that the word is
//! false or that somebody is working on the file, and nothing is judged.
//!
//! The time of the last change of the inode cannot be set back by a program, so a write that was
//! undone shows as well, and the folder's shows a file made or removed next to the input. Where
//! there is no such time (Windows), the key changes nothing.

use super::exec::at;
use super::{CaseSpec, DiffOptions};
use anyhow::{Result, bail};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Whether the key does anything on this system.
pub(super) fn applies(opts: &DiffOptions) -> bool {
    cfg!(unix) && opts.inputs_read_only
}

/// What every report says while the key is on.
pub(crate) fn note() -> &'static str {
    if cfg!(unix) {
        "`inputs_read_only = true` in riir.toml: no input is put back, a run during which one \
         changes ends in an error, and a lock or a cache that the programs keep for one is not seen"
    } else {
        "`inputs_read_only = true` in riir.toml: it changes nothing here, only on Linux and macOS"
    }
}

/// Device, inode and the two times.
type Stamp = Option<(u64, u64, i64, i64, i64, i64)>;

struct Input {
    /// The file by the name the case gives it, and behind links.
    paths: Vec<PathBuf>,
    file: Vec<Stamp>,
    folder: Vec<Stamp>,
}

impl Input {
    fn files(paths: &[PathBuf]) -> Vec<Stamp> {
        paths.iter().map(|p| stamp(p, false)).collect()
    }

    fn folders(paths: &[PathBuf]) -> Vec<Stamp> {
        paths.iter().map(|p| stamp(folder(p), true)).collect()
    }
}

fn folder(path: &Path) -> &Path {
    match path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p,
        _ => Path::new("."),
    }
}

/// The inputs that nobody is to write, as they were. Empty without the key.
#[derive(Default)]
pub(super) struct ReadOnly {
    /// By the name a case gives each.
    inputs: BTreeMap<PathBuf, Input>,
}

impl ReadOnly {
    /// Look at the inputs of the cases, before anything runs.
    pub(super) fn before(opts: &DiffOptions, cases: &[CaseSpec]) -> Self {
        let mut read_only = ReadOnly::default();
        if !applies(opts) {
            return read_only;
        }
        let names = cases.iter().flat_map(|c| c.input.iter().chain(&c.stdin));
        let home = opts.dir.as_deref().unwrap_or(Path::new("."));
        // Failures are saved under `.riir`: made now, so that its appearing is no change.
        if names
            .clone()
            .any(|n| folder(&at(opts.dir.as_deref(), n)) == home)
        {
            let _ = std::fs::create_dir_all(home.join(".riir"));
        }
        for name in names {
            let full = at(opts.dir.as_deref(), name);
            let mut paths = vec![std::fs::canonicalize(&full).unwrap_or_else(|_| full.clone())];
            paths.push(full);
            paths.dedup();
            let input = Input {
                file: Input::files(&paths),
                folder: Input::folders(&paths),
                paths,
            };
            read_only.inputs.entry(name.clone()).or_insert(input);
        }
        read_only
    }

    /// The input is not to be put back.
    pub(super) fn holds(&self, name: &Path) -> bool {
        self.inputs.contains_key(name)
    }

    /// An error, naming the file, when an input or its folder is not as it was.
    pub(super) fn check(&self) -> Result<()> {
        let mut inputs = self.inputs.iter();
        let written = inputs.find(|(_, i)| Input::files(&i.paths) != i.file);
        let what = match written {
            Some((name, _)) => format!("`{}` changed", name.display()),
            None => {
                let mut inputs = self.inputs.iter();
                match inputs.find(|(_, i)| Input::folders(&i.paths) != i.folder) {
                    Some((name, _)) => format!("a file came or went beside `{}`", name.display()),
                    None => return Ok(()),
                }
            }
        };
        bail!(
            "{what} while the cases ran, and `inputs_read_only = true` in riir.toml says that the \
             programs only read their inputs: either that is not so, or somebody is working on it. \
             Nothing was put back and nothing is judged: take the key out, or run again"
        )
    }
}

#[cfg(unix)]
fn stamp(path: &Path, follow: bool) -> Stamp {
    use std::os::unix::fs::MetadataExt;
    let m = if follow {
        std::fs::metadata(path)
    } else {
        std::fs::symlink_metadata(path)
    };
    m.ok().map(|m| {
        (
            m.dev(),
            m.ino(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        )
    })
}

#[cfg(not(unix))]
fn stamp(_: &Path, _: bool) -> Stamp {
    None
}
