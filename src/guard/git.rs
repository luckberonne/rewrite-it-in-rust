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
    /// The commit `name` points at. It differs from `commit` when `name` is not in the history
    /// of HEAD, and `commit` is where the two meet.
    pub tip: String,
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
            _ => tip.clone(),
        };
        Ok(Self {
            top: PathBuf::from(text(&top)),
            prefix,
            name: base.to_string(),
            commit,
            tip,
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

    /// Unpack the contract's folder as the base had it into `into`. `false` when the base had no
    /// such folder. Needs `tar`, which Linux, macOS and Windows 10 all ship.
    pub fn unpack(&self, into: &Path) -> Result<bool> {
        let tree = format!("{}:{}", self.commit, self.prefix);
        if !git(&self.top, &["cat-file", "-e", &tree])?.status.success() {
            return Ok(false);
        }
        std::fs::create_dir_all(into)?;
        let archive = git(&self.top, &["archive", "--format=tar", &tree])?;
        if !archive.status.success() {
            bail!("git cannot unpack {tree}");
        }
        let mut tar = Command::new("tar")
            .arg("-x")
            .arg("-C")
            .arg(into)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .map_err(|e| anyhow::anyhow!("cannot run `tar` to unpack the base: {e}"))?;
        if let Some(mut stdin) = tar.stdin.take() {
            std::io::Write::write_all(&mut stdin, &archive.stdout)?;
        }
        if !tar.wait()?.success() {
            bail!("`tar` could not unpack {tree}");
        }
        Ok(true)
    }

    /// A path of the repository as seen from the contract's folder: `../parity/a` for a file
    /// beside it. `None` for a hidden file or folder below the common part.
    fn seen_from_folder(&self, name: &str) -> Option<PathBuf> {
        let folder: Vec<&str> = self.prefix.split('/').filter(|p| !p.is_empty()).collect();
        let parts: Vec<&str> = name.split('/').collect();
        let common = folder
            .iter()
            .zip(&parts)
            .take_while(|(a, b)| a == b)
            .count();
        if parts[common..].iter().any(|p| p.starts_with('.')) {
            return None;
        }
        let up = std::iter::repeat_n("..", folder.len() - common);
        Some(up.chain(parts[common..].iter().copied()).collect())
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
        let names: Vec<PathBuf> = String::from_utf8_lossy(&out.stdout)
            .split('\0')
            .filter(|n| !n.is_empty())
            .filter_map(|n| self.seen_from_folder(n))
            .collect();
        Ok((!names.is_empty()).then_some(names))
    }
}
