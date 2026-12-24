//! Are these files of the base still what they were? Asked for all of them at once: blob ids
//! first, and only what differs is read.

mod filtered;

use super::git::{Snapshot, Tracked, piped};
use anyhow::{Result, bail};
use std::path::{Path, PathBuf};

/// What a comparison found. Links are not compared here: see `changed`.
#[derive(Default)]
pub struct Compared<'a> {
    /// Each file that is not what it was, with how.
    pub changed: Vec<(PathBuf, String)>,
    pub gone: Vec<&'a Tracked<'a>>,
    /// Each file that could not be compared, with why.
    pub unknown: Vec<(PathBuf, String)>,
    /// The ones of `changed` that only `git status` can tell about: written since git noted them.
    pub unrecorded: Vec<PathBuf>,
}

impl Compared<'_> {
    fn edited(&mut self, path: &Path) {
        let what = format!("{} was edited since the base", path.display());
        self.changed.push((path.to_path_buf(), what));
    }
}

/// Compare `files` with what is at their paths below `dir`, the contract's folder.
pub fn compare<'a>(dir: &Path, base: &Snapshot, files: &[&'a Tracked<'a>]) -> Result<Compared<'a>> {
    let mut out = Compared::default();
    let mut present = Vec::new();
    for file in files {
        let here = dir.join(&file.path);
        if here.is_symlink() {
            let shown = file.path.display();
            let what = format!("{shown} was a file at the base and is a link now");
            out.changed.push((file.path.clone(), what));
        } else if here.is_file() {
            present.push(*file);
        } else {
            out.gone.push(*file);
        }
    }
    let paths: Vec<PathBuf> = present.iter().map(|f| dir.join(&f.path)).collect();
    let differ: Vec<&Tracked> = present
        .into_iter()
        .zip(blob_ids(base, &paths)?)
        .filter(|(file, id)| id.as_deref() != Some(file.id.as_str()))
        .map(|(file, _)| file)
        .collect();
    filtered::judge(dir, &differ, &mut out)?;
    Ok(out)
}

/// The id git would give each file as it is on disk, with no filter run; `None` for one that
/// cannot be asked about, which is then compared byte by byte.
pub fn blob_ids(base: &Snapshot, paths: &[PathBuf]) -> Result<Vec<Option<String>>> {
    let askable = |p: &PathBuf| !p.as_os_str().as_encoded_bytes().contains(&b'\n');
    let mut input = Vec::new();
    for path in paths.iter().filter(|p| askable(p)) {
        input.extend_from_slice(path.as_os_str().as_encoded_bytes());
        input.push(b'\n');
    }
    // No process to start when there is nothing to hash.
    if input.is_empty() {
        return Ok(vec![None; paths.len()]);
    }
    let args = ["hash-object", "--no-filters", "--stdin-paths"];
    let out = piped(base.top(), &args, input)?;
    if !out.status.success() {
        bail!("git could not hash the files of the working tree");
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines = text.lines().map(String::from);
    Ok(paths
        .iter()
        .map(|p| askable(p).then(|| lines.next()).flatten())
        .collect())
}
