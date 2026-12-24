//! The files of the base with their blob ids, listed and read in bulk: one `git` process for
//! many files. Submodules are opened only where the caller needs them.

use super::{LINK, MODULE, Snapshot, git, path_of};
use anyhow::{Result, bail};
use std::ffi::OsStr;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

/// A file or link of the base.
pub struct Tracked<'a> {
    /// The repository that has it: the project's, or a submodule's.
    pub repo: &'a Snapshot,
    /// Its path from the top of that repository.
    pub spot: String,
    /// Its path from the contract's folder.
    pub path: PathBuf,
    pub id: String,
    pub link: bool,
}

/// Run `git` in `dir`, writing `input` to it, and give back what it printed.
pub fn piped(dir: &Path, args: &[&str], input: Vec<u8>) -> Result<std::process::Output> {
    piped_with(dir, args, input, &[])
}

/// `piped`, with variables for that run.
pub fn piped_with(
    dir: &Path,
    args: &[&str],
    input: Vec<u8>,
    env: &[(&str, &OsStr)],
) -> Result<std::process::Output> {
    let mut child = Command::new("git")
        .envs(env.iter().copied())
        .arg("--no-replace-objects")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let Some(mut stdin) = child.stdin.take() else {
        bail!("cannot talk to `git`");
    };
    // Written from another thread: git answers while it is still being asked.
    let asking = std::thread::spawn(move || stdin.write_all(&input));
    let out = child.wait_with_output();
    let _ = asking.join();
    Ok(out?)
}

impl Snapshot {
    /// The top folder of the repository.
    pub fn top(&self) -> &Path {
        &self.top
    }

    /// The id of the commit compared with.
    pub fn commit(&self) -> &str {
        &self.commit
    }

    /// The files under the contract's folder, hidden ones included. A submodule that is not checked
    /// out is an error when `needed` says its folder matters, or when something is in it; an empty
    /// one elsewhere holds nothing anyone could read.
    pub fn tracked(&self, needed: &dyn Fn(&Path) -> bool) -> Result<Vec<Tracked<'_>>> {
        let mut out = Vec::new();
        self.tracked_below(&self.prefix, Path::new(""), needed, &mut out)?;
        Ok(out)
    }

    fn tracked_below<'a>(
        &'a self,
        prefix: &str,
        from: &Path,
        needed: &dyn Fn(&Path) -> bool,
        out: &mut Vec<Tracked<'a>>,
    ) -> Result<()> {
        let tree = format!("{}:{prefix}", self.commit);
        if !git(&self.top, &["cat-file", "-e", &tree])?.status.success() {
            return Ok(());
        }
        let listed = git(&self.top, &["ls-tree", "-r", "-z", "--full-tree", &tree])?;
        if !listed.status.success() {
            bail!("git cannot list {tree}");
        }
        for line in listed.stdout.split(|b| *b == 0).filter(|l| !l.is_empty()) {
            let Some(tab) = line.iter().position(|b| *b == b'\t') else {
                bail!("git listed {tree} in a way that cannot be read");
            };
            let meta = String::from_utf8_lossy(&line[..tab]);
            let name = path_of(&line[tab + 1..]);
            let path = from.join(&name);
            let spot = format!("{prefix}{}", String::from_utf8_lossy(&line[tab + 1..]));
            let [mode, _, id] = meta.split(' ').collect::<Vec<_>>()[..] else {
                bail!("git listed {tree} in a way that cannot be read");
            };
            if mode != MODULE {
                out.push(Tracked {
                    repo: self,
                    spot,
                    path,
                    id: id.to_string(),
                    link: mode == LINK,
                });
                continue;
            }
            let Some(module) = self.modules()?.iter().find(|m| m.spot == spot) else {
                continue;
            };
            let on_disk = std::fs::read_dir(self.top.join(&spot))
                .is_ok_and(|mut entries| entries.next().is_some());
            if module.repo.is_some() || on_disk || needed(&path) {
                module.repo()?.tracked_below("", &path, needed, out)?;
            }
        }
        Ok(())
    }

    /// The stored bytes of blobs, in the order asked, with one `git cat-file`.
    pub fn blobs(&self, ids: &[&str]) -> Result<Vec<Vec<u8>>> {
        let asked: String = ids.iter().map(|id| format!("{id}\n")).collect();
        let out = piped(&self.top, &["cat-file", "--batch"], asked.into_bytes())?;
        if !out.status.success() {
            bail!("git could not read the files of the base");
        }
        let mut rest = out.stdout.as_slice();
        let mut blobs = Vec::with_capacity(ids.len());
        for id in ids {
            let end = rest.iter().position(|b| *b == b'\n').unwrap_or(0);
            let head = String::from_utf8_lossy(&rest[..end]);
            let size = head.rsplit_once("blob ").map(|(_, n)| n.parse());
            let Some(Ok(size)) = size else {
                bail!("git cannot read {id} of the base");
            };
            rest = &rest[end + 1..];
            let mut bytes = vec![0; size];
            rest.read_exact(&mut bytes)?;
            rest.read_exact(&mut [0])?;
            blobs.push(bytes);
        }
        Ok(blobs)
    }
}
