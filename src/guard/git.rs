//! The base version of the contract, read through the `git` program (as `status` does).

use anyhow::{Result, bail};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};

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
        // `git replace` can stand another commit in for the base without changing its name.
        .arg("--no-replace-objects")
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

/// A path as git stores it: bytes, which are not always text.
fn path_of(bytes: &[u8]) -> PathBuf {
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        PathBuf::from(std::ffi::OsStr::from_bytes(bytes))
    }
    #[cfg(not(unix))]
    {
        PathBuf::from(String::from_utf8_lossy(bytes).into_owned())
    }
}

/// Write a file of the base with what git keeps of it: its bytes, and whether it runs or is a link.
fn write_file(into: &Path, rel: &Path, mode: &str, bytes: &[u8]) -> Result<()> {
    let path = &into.join(rel);
    // Nothing is written through a link, nor over what is already there: a tree that lists a link
    // and then a file below it, or a name twice, is not a base to unpack.
    if path.symlink_metadata().is_ok() {
        bail!("the base lists {} twice", path.display());
    }
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
        for up in rel
            .ancestors()
            .skip(1)
            .filter(|a| !a.as_os_str().is_empty())
        {
            let link = into.join(up).symlink_metadata();
            if link.is_ok_and(|m| m.file_type().is_symlink()) {
                bail!("the base has a file below the link {}", up.display());
            }
        }
    }
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::fs::PermissionsExt;
        if mode == "120000" {
            std::os::unix::fs::symlink(std::ffi::OsStr::from_bytes(bytes), path)?;
            return Ok(());
        }
        std::fs::write(path, bytes)?;
        if mode == "100755" {
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755))?;
        }
    }
    #[cfg(not(unix))]
    {
        let _ = mode;
        std::fs::write(path, bytes)?;
    }
    Ok(())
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
    /// such folder. The files are read as they are stored: `git archive` and `git checkout` obey
    /// `.git/info/attributes`, which is in no commit and can leave files out or rewrite them.
    pub fn unpack(&self, into: &Path) -> Result<bool> {
        let tree = format!("{}:{}", self.commit, self.prefix);
        if !git(&self.top, &["cat-file", "-e", &tree])?.status.success() {
            return Ok(false);
        }
        std::fs::create_dir_all(into)?;
        let listed = git(&self.top, &["ls-tree", "-r", "-z", "--full-tree", &tree])?;
        if !listed.status.success() {
            bail!("git cannot list {tree}");
        }
        let mut files = Vec::new();
        for line in listed.stdout.split(|b| *b == 0).filter(|l| !l.is_empty()) {
            let Some(tab) = line.iter().position(|b| *b == b'\t') else {
                bail!("git listed {tree} in a way that cannot be read");
            };
            let (meta, name) = (String::from_utf8_lossy(&line[..tab]), &line[tab + 1..]);
            let meta: Vec<&str> = meta.split(' ').collect();
            // A submodule is a commit of another repository: its files are not here.
            if let [mode, "blob", id] = meta[..] {
                files.push((mode.to_string(), id.to_string(), path_of(name)));
            }
        }
        self.write_blobs(&files, into)?;
        Ok(true)
    }

    fn write_blobs(&self, files: &[(String, String, PathBuf)], into: &Path) -> Result<()> {
        let mut child = Command::new("git")
            .arg("--no-replace-objects")
            .arg("-C")
            .arg(&self.top)
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let (Some(mut stdin), Some(stdout)) = (child.stdin.take(), child.stdout.take()) else {
            bail!("cannot talk to `git cat-file`");
        };
        let ids: String = files.iter().map(|(_, id, _)| format!("{id}\n")).collect();
        // Asked from another thread: git answers while it is still being asked.
        let asking = std::thread::spawn(move || stdin.write_all(ids.as_bytes()));
        let done = Self::read_blobs(files, BufReader::new(stdout), into);
        if done.is_err() {
            // Not left running, nor as a zombie, when what came back could not be used.
            let _ = child.kill();
        }
        let waited = child.wait();
        let _ = asking.join();
        done?;
        if !waited?.success() {
            bail!("git could not read the files of the base");
        }
        Ok(())
    }

    fn read_blobs(
        files: &[(String, String, PathBuf)],
        mut answers: BufReader<std::process::ChildStdout>,
        into: &Path,
    ) -> Result<()> {
        for (mode, id, name) in files {
            let mut head = String::new();
            answers.read_line(&mut head)?;
            let size = head.trim().rsplit_once("blob ").map(|(_, n)| n.parse());
            let Some(Ok(size)) = size else {
                bail!("git cannot read {} ({id}) of the base", name.display());
            };
            let mut bytes = vec![0; size];
            answers.read_exact(&mut bytes)?;
            answers.read_exact(&mut [0])?;
            if !name.components().all(|c| matches!(c, Component::Normal(_))) {
                bail!(
                    "the base has a file with a path outside it: {}",
                    name.display()
                );
            }
            write_file(into, name, mode, &bytes)?;
        }
        Ok(())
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
        // The project's own folder has no path to name: an empty pathspec is an error for git.
        let mut args = vec!["ls-tree", "-r", "--name-only", "-z", &self.commit];
        if !spot.is_empty() {
            args.extend(["--", &spot]);
        }
        let out = git(&self.top, &args)?;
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
