//! Where the base version comes from: a git ref, or a file.

use super::git::{Held, Snapshot};
use anyhow::{Context, Result, bail};
use std::path::{Path, PathBuf};

/// What the current contract is compared with.
pub enum Base {
    /// A branch, tag or commit; the contract is read as it was where this branch left it.
    Ref(String),
    /// That commit itself, wherever this branch is now.
    Commit(String),
    /// A copy of the contract. Files it points to are looked for next to it.
    File(PathBuf),
}

/// An opened base.
pub(crate) enum Source {
    Git(Snapshot, PathBuf),
    File { dir: PathBuf, file: PathBuf },
}

impl Base {
    pub(crate) fn open(&self, dir: &Path, file: &Path) -> Result<Source> {
        match self {
            Base::Ref(name) => Ok(Source::Git(Snapshot::open(dir, name)?, file.to_path_buf())),
            Base::Commit(commit) => Ok(Source::Git(
                Snapshot::exact(dir, commit)?,
                file.to_path_buf(),
            )),
            Base::File(path) => {
                if !path.is_file() {
                    bail!("the base contract {} does not exist", path.display());
                }
                let dir = path.parent().filter(|p| !p.as_os_str().is_empty());
                Ok(Source::File {
                    dir: std::path::absolute(dir.unwrap_or(Path::new(".")))?,
                    file: path.file_name().map(PathBuf::from).unwrap_or_default(),
                })
            }
        }
    }
}

impl Source {
    pub(crate) fn describe(&self) -> String {
        match self {
            Source::Git(s, _) => {
                let short: String = s.commit.chars().take(8).collect();
                format!("`{}` ({short})", s.name)
            }
            Source::File { dir, file } => dir.join(file).display().to_string(),
        }
    }

    /// The base contract. A base that has none is an error, not a pass: nothing says what it checked.
    pub(crate) fn contract(&self) -> Result<String> {
        let bytes = match self {
            Source::Git(s, file) => s.read(file)?.with_context(|| {
                format!(
                    "{} has no {} in {}: there is nothing to compare with (the pull request that adds \
                     the contract has no base: let CI run the guard only when the base has the file, \
                     see the parity skill)",
                    s.name,
                    file.display(),
                    self.describe()
                )
            })?,
            Source::File { dir, file } => std::fs::read(dir.join(file))
                .with_context(|| format!("cannot read {}", dir.join(file).display()))?,
        };
        String::from_utf8(bytes).context("the base contract is not text")
    }

    /// A file the base had, relative to the contract's folder.
    pub(crate) fn read(&self, rel: &Path) -> Result<Option<Vec<u8>>> {
        match self {
            Source::Git(s, _) => s.read(rel),
            Source::File { dir, .. } => match std::fs::read(dir.join(rel)) {
                Ok(b) => Ok(Some(b)),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
                Err(e) => Err(e).with_context(|| format!("cannot read {}", rel.display())),
            },
        }
    }

    /// The files the base had under a path, none when it had nothing there. `None` when the base
    /// cannot say: a copy of the contract has no folder of inputs.
    pub(crate) fn files(&self, rel: &Path) -> Result<Option<Vec<Held>>> {
        match self {
            Source::Git(s, _) => Ok(Some(s.held(rel, false)?.unwrap_or_default())),
            Source::File { .. } => Ok(None),
        }
    }

    /// What differs now at a link the base had, or at what it leads to. `None` when nothing does.
    pub(crate) fn link_changed(&self, dir: &Path, link: &Path) -> Result<Option<String>> {
        match self {
            Source::Git(s, _) => super::changed(s, dir, link, &|_| false),
            Source::File { .. } => Ok(None),
        }
    }
}
