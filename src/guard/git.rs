//! The base version of the contract, read through the `git` program (as `status` does).

use anyhow::{Result, bail};
use std::path::{Component, Path, PathBuf};
use std::process::Command;

/// The commit the contract is compared with, and where the contract's folder sits in the repository.
pub struct Snapshot {
    top: PathBuf,
    /// The contract's folder from the top of the repository, with a trailing `/`, or empty.
    prefix: String,
    /// What the user typed, and the commit it came to.
    pub name: String,
    pub commit: String,
}

fn git(dir: &Path, args: &[&str]) -> Result<std::process::Output> {
    Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .map_err(|e| {
            anyhow::anyhow!(
                "cannot run `git` ({e}): install it, or give the base as a file with --base-file"
            )
        })
}

fn text(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

impl Snapshot {
    /// Find the commit for `base`: the point where this branch left it, so that what the base
    /// branch changed since is not blamed on the pull request.
    pub fn open(dir: &Path, base: &str) -> Result<Self> {
        let top = git(dir, &["rev-parse", "--show-toplevel"])?;
        if !top.status.success() {
            bail!(
                "{} is not inside a git repository: give the base as a file with --base-file",
                dir.display()
            );
        }
        let prefix = text(&git(dir, &["rev-parse", "--show-prefix"])?);
        let shallow = text(&git(dir, &["rev-parse", "--is-shallow-repository"])?) == "true";
        let spec = format!("{base}^{{commit}}");
        let found = git(dir, &["rev-parse", "--verify", "--quiet", &spec])?;
        if !found.status.success() {
            if shallow {
                bail!(
                    "git has no `{base}` here, and this is a shallow clone: fetch more history \
                     (in GitHub Actions, `fetch-depth: 0` on actions/checkout)"
                );
            }
            bail!(
                "git has no `{base}`: give a branch, tag or commit that exists here (try `git fetch`)"
            );
        }
        let tip = text(&found);
        let commit = match git(dir, &["merge-base", &tip, "HEAD"])? {
            out if out.status.success() => text(&out),
            _ if shallow => bail!(
                "this is a shallow clone and the history does not reach `{base}`: fetch more \
                 (in GitHub Actions, `fetch-depth: 0` on actions/checkout)"
            ),
            _ => tip,
        };
        Ok(Self {
            top: PathBuf::from(text(&top)),
            prefix,
            name: base.to_string(),
            commit,
        })
    }

    /// The path in the repository of one relative to the contract's folder.
    fn spot(&self, rel: &Path) -> Option<String> {
        let mut parts: Vec<String> = self
            .prefix
            .split('/')
            .filter(|p| !p.is_empty())
            .map(String::from)
            .collect();
        for part in rel.components() {
            match part {
                Component::Normal(p) => parts.push(p.to_string_lossy().into_owned()),
                Component::ParentDir => {
                    parts.pop()?;
                }
                Component::CurDir => {}
                _ => return None,
            }
        }
        Some(parts.join("/"))
    }

    /// The file as the base had it, `None` when it had none.
    pub fn read(&self, rel: &Path) -> Result<Option<Vec<u8>>> {
        let Some(spot) = self.spot(rel) else {
            bail!("`{}` is outside the repository", rel.display());
        };
        let object = format!("{}:{spot}", self.commit);
        if !git(&self.top, &["cat-file", "-e", &object])?
            .status
            .success()
        {
            return Ok(None);
        }
        let out = git(&self.top, &["show", &object])?;
        if !out.status.success() {
            bail!("git cannot show {object}");
        }
        Ok(Some(out.stdout))
    }

    /// The files the base had at that path (one file, or a folder's, not hidden), relative to the
    /// contract's folder. `None` when it had nothing there.
    pub fn files(&self, rel: &Path) -> Result<Option<Vec<PathBuf>>> {
        let Some(spot) = self.spot(rel) else {
            bail!("`{}` is outside the repository", rel.display());
        };
        let out = git(
            &self.top,
            &[
                "ls-tree",
                "-r",
                "--name-only",
                "-z",
                &self.commit,
                "--",
                &spot,
            ],
        )?;
        if !out.status.success() {
            bail!("git cannot list {spot} in {}", self.commit);
        }
        let from = self.prefix.len();
        let names: Vec<PathBuf> = String::from_utf8_lossy(&out.stdout)
            .split('\0')
            .filter(|n| !n.is_empty())
            .filter(|n| !n[from..].split('/').any(|p| p.starts_with('.')))
            .map(|n| PathBuf::from(&n[from..]))
            .collect();
        Ok((!names.is_empty()).then_some(names))
    }
}
