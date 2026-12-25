//! The base version of the contract, read through the `git` program (as `status` does).

mod tracked;
pub use tracked::{Tracked, piped, piped_with};

use anyhow::{Result, bail};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::OnceLock;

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
    modules: OnceLock<Vec<Module>>,
    /// Where this repository is in the outermost one, with a trailing `/`: empty for that one.
    under: String,
    /// The submodule of the outermost one that leads here.
    outer: Option<String>,
}

/// A submodule of the base. The base has only the commit of another repository, and that one has the
/// files: a commit is named by its content, so what it says there is what was pinned.
struct Module {
    /// Its folder, from the top of the repository.
    spot: String,
    /// The same from the top of the outermost repository, which is how a person knows it.
    shown: String,
    /// The submodule of the outermost repository that holds it, or is it.
    outermost: String,
    /// `None` when it is not checked out, so that nobody can say what it had.
    repo: Option<Snapshot>,
}

/// The mode git gives a symbolic link.
const LINK: &str = "120000";

/// The mode git gives a submodule.
const MODULE: &str = "160000";

/// A file the base had, relative to the contract's folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Held {
    pub path: PathBuf,
    /// A symbolic link: what git keeps of it is where it leads.
    pub link: bool,
}

/// The entries of a `-z` listing.
fn text_of(listed: &[u8]) -> Vec<String> {
    listed
        .split(|&b| b == 0)
        .filter(|e| !e.is_empty())
        .map(|e| String::from_utf8_lossy(e).into_owned())
        .collect()
}

pub(super) fn git(dir: &Path, args: &[&str]) -> Result<std::process::Output> {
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

/// A path that git printed on a line of its own: a space at its start or end is part of it.
fn line(out: &std::process::Output) -> String {
    String::from_utf8_lossy(&out.stdout)
        .trim_end_matches(['\n', '\r'])
        .to_string()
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
        if mode == LINK {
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

impl Module {
    fn repo(&self) -> Result<&Snapshot> {
        match &self.repo {
            Some(repo) => Ok(repo),
            None => bail!(
                "the submodule {} does not have here the commit that the base names, so nothing says what its files were: run `git submodule update --init --recursive -- {}`",
                self.shown,
                // git knows a nested one only through the one of its own that holds it.
                self.outermost
            ),
        }
    }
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
        let prefix = line(&git(dir, &["rev-parse", "--show-prefix"])?);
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
            top: PathBuf::from(line(&top)),
            prefix,
            name: base.to_string(),
            commit,
            tip,
            modules: OnceLock::new(),
            under: String::new(),
            outer: None,
        })
    }

    /// The files under the contract's folder, without those of submodules.
    pub(super) fn own_files(&self) -> Result<Vec<String>> {
        let rev = format!("{}:{}", self.commit, self.prefix);
        let out = git(&self.top, &["ls-tree", "-r", "--name-only", "-z", &rev])?;
        Ok(text_of(&out.stdout))
    }

    /// The commit `rev` itself, not where this branch left it.
    pub fn exact(dir: &Path, rev: &str) -> Result<Self> {
        let mut found = Self::open(dir, rev)?;
        found.commit = found.tip.clone();
        Ok(found)
    }

    /// The submodules the base had, anywhere in the repository.
    fn modules(&self) -> Result<&[Module]> {
        if let Some(known) = self.modules.get() {
            return Ok(known);
        }
        let out = git(&self.top, &["ls-tree", "-r", "-z", &self.commit])?;
        if !out.status.success() {
            bail!("git cannot list {}", self.commit);
        }
        let found = String::from_utf8_lossy(&out.stdout)
            .split('\0')
            .filter_map(|line| line.split_once('\t'))
            .filter(|(meta, _)| meta.starts_with(MODULE))
            .filter_map(|(meta, name)| {
                let commit = meta.split(' ').nth(2)?;
                Some(Module {
                    spot: name.to_string(),
                    shown: format!("{}{name}", self.under),
                    outermost: self.outer.clone().unwrap_or_else(|| name.to_string()),
                    repo: self.module(name, commit),
                })
            })
            .collect();
        Ok(self.modules.get_or_init(|| found))
    }

    fn module(&self, spot: &str, commit: &str) -> Option<Snapshot> {
        let dir = self.top.join(spot);
        // In an empty folder git answers for the repository around it, which does not have the commit.
        let top = git(&dir, &["rev-parse", "--show-toplevel"]).ok()?;
        let found = git(&dir, &["cat-file", "-e", &format!("{commit}^{{commit}}")]).ok()?;
        (top.status.success() && found.status.success()).then(|| Snapshot {
            top: PathBuf::from(line(&top)),
            prefix: String::new(),
            name: commit.to_string(),
            commit: commit.to_string(),
            tip: commit.to_string(),
            modules: OnceLock::new(),
            under: format!("{}{spot}/", self.under),
            outer: Some(self.outer.clone().unwrap_or_else(|| spot.to_string())),
        })
    }

    /// The submodule that has `spot`, and the path in it: empty for its own folder.
    fn within<'a>(&'a self, spot: &'a str) -> Result<Option<(&'a Module, &'a str)>> {
        Ok(self.modules()?.iter().find_map(|m| {
            let rest = spot.strip_prefix(m.spot.as_str())?;
            (rest.is_empty() || rest.starts_with('/')).then(|| (m, rest.trim_start_matches('/')))
        }))
    }

    /// The path in the repository of one relative to the contract's folder.
    pub(super) fn spot(&self, rel: &Path) -> Option<String> {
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
        self.read_spot(&spot)
    }

    pub(super) fn read_spot(&self, spot: &str) -> Result<Option<Vec<u8>>> {
        match self.within(spot)? {
            Some((_, "")) => return Ok(None),
            Some((module, rest)) => return module.repo()?.read_spot(rest),
            None => {}
        }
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
            // A submodule is a commit of another repository, which has its files.
            if let [mode, "blob", id] = meta[..] {
                files.push((mode.to_string(), id.to_string(), path_of(name)));
            }
        }
        self.write_blobs(&files, into)?;
        for module in self.modules()? {
            // One that is not checked out leaves an empty folder, as in a clone.
            if let (Some(rest), Some(repo)) = (module.spot.strip_prefix(&self.prefix), &module.repo)
            {
                repo.unpack(&into.join(rest))?;
            }
        }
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
    /// beside it. `None` for a hidden file or folder below the common part, unless `hidden`.
    fn seen_from_folder(&self, name: &str, hidden: bool) -> Option<PathBuf> {
        let folder: Vec<&str> = self.prefix.split('/').filter(|p| !p.is_empty()).collect();
        let parts: Vec<&str> = name.split('/').filter(|p| !p.is_empty()).collect();
        let common = folder
            .iter()
            .zip(&parts)
            .take_while(|(a, b)| a == b)
            .count();
        if !hidden && parts[common..].iter().any(|p| p.starts_with('.')) {
            return None;
        }
        let up = std::iter::repeat_n("..", folder.len() - common);
        Some(up.chain(parts[common..].iter().copied()).collect())
    }

    /// The files the base had at that path (one file, or a folder's, not hidden), relative to the
    /// contract's folder. `None` when it had nothing there.
    pub fn files(&self, rel: &Path) -> Result<Option<Vec<PathBuf>>> {
        let held = self.held(rel, false)?;
        Ok(held.map(|files| files.into_iter().map(|f| f.path).collect()))
    }

    /// `files`, with which of them are links; also the hidden ones, when `hidden`.
    pub fn held(&self, rel: &Path, hidden: bool) -> Result<Option<Vec<Held>>> {
        let Some(spot) = self.spot(rel) else {
            bail!("`{}` is outside the repository", rel.display());
        };
        let files: Vec<Held> = self
            .listed(&spot)?
            .into_iter()
            .filter_map(|(name, link)| {
                Some(Held {
                    path: self.seen_from_folder(&name, hidden)?,
                    link,
                })
            })
            .collect();
        Ok((!files.is_empty()).then_some(files))
    }

    /// The files at a path of the repository, those of submodules included, and which are links.
    fn listed(&self, spot: &str) -> Result<Vec<(String, bool)>> {
        if let Some((module, rest)) = self.within(spot)? {
            let files = module.repo()?.listed(rest)?;
            return Ok(files
                .into_iter()
                .map(|(name, link)| (format!("{}/{name}", module.spot), link))
                .collect());
        }
        // The project's own folder has no path to name: an empty pathspec is an error for git.
        let mut args = vec!["ls-tree", "-r", "-z", &self.commit];
        if !spot.is_empty() {
            args.extend(["--", spot]);
        }
        let out = git(&self.top, &args)?;
        if !out.status.success() {
            bail!("git cannot list {spot} in {}", self.commit);
        }
        let mut files = Vec::new();
        for line in String::from_utf8_lossy(&out.stdout).split('\0') {
            match line.split_once('\t') {
                Some((meta, name)) if meta.starts_with(MODULE) => files.extend(self.listed(name)?),
                Some((meta, name)) => files.push((name.to_string(), meta.starts_with(LINK))),
                None => {}
            }
        }
        Ok(files)
    }

    /// The mode the base stored at a path of the repository, `None` when it had nothing there.
    fn mode(&self, spot: &str) -> Result<Option<String>> {
        if let Some((module, rest)) = self.within(spot)?.filter(|(_, rest)| !rest.is_empty()) {
            return module.repo()?.mode(rest);
        }
        let out = git(&self.top, &["ls-tree", "-z", &self.commit, "--", spot])?;
        if !out.status.success() {
            bail!("git cannot list {spot} in {}", self.commit);
        }
        let text = String::from_utf8_lossy(&out.stdout);
        let line = text
            .split('\0')
            .filter_map(|line| line.split_once('\t'))
            .find(|(_, name)| *name == spot);
        Ok(line.and_then(|(meta, _)| meta.split(' ').next().map(String::from)))
    }

    /// Whether the base had a file, a link or a folder at that path. Links on the way are not followed.
    pub fn has(&self, rel: &Path) -> Result<bool> {
        match self.spot(rel) {
            Some(spot) if spot.is_empty() => Ok(true),
            Some(spot) => Ok(self.mode(&spot)?.is_some()),
            None => Ok(false),
        }
    }

    /// Where a path leads once the links the base had on the way are followed, relative to the
    /// contract's folder; the base may have nothing there. `None` when it leaves the repository
    /// or goes round in circles.
    pub fn follow(&self, rel: &Path) -> Result<Option<PathBuf>> {
        const HOPS: usize = 40;
        let Some(spot) = self.spot(rel) else {
            return Ok(None);
        };
        let split =
            |path: &str| -> Vec<String> { path.split('/').rev().map(String::from).collect() };
        // Read from the end: what a link leads to goes before what is left of the path.
        let mut left = split(&spot);
        let mut at: Vec<String> = Vec::new();
        let mut hops = 0;
        while let Some(part) = left.pop() {
            match part.as_str() {
                "" | "." => continue,
                ".." => {
                    if at.pop().is_none() {
                        return Ok(None);
                    }
                    continue;
                }
                _ => at.push(part),
            }
            let here = at.join("/");
            if self.mode(&here)?.is_none_or(|mode| mode != LINK) {
                continue;
            }
            let target = self.read_spot(&here)?.unwrap_or_default();
            let target = String::from_utf8_lossy(&target).into_owned();
            hops += 1;
            if hops > HOPS || target.starts_with('/') || Path::new(&target).is_absolute() {
                return Ok(None);
            }
            at.pop();
            left.extend(split(&target));
        }
        Ok(self.seen_from_folder(&at.join("/"), true))
    }
}
