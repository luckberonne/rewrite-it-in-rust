//! Files that git was told not to look at (`update-index --assume-unchanged`, `--skip-worktree`):
//! the disk can hold one thing and every commit another, and what was judged here is not what a
//! clean checkout has.

use super::base::Source;
use super::git::git;
use super::{Verdict, same_content};
use anyhow::Result;
use std::path::Path;

pub(super) fn compare(source: &Source, dir: &Path, out: &mut Verdict) -> Result<()> {
    if !matches!(source, Source::Git(..)) {
        return Ok(());
    }
    // `ls-files -v`: a lower case letter is assume-unchanged, `S` is skip-worktree.
    let listed = git(dir, &["ls-files", "-v", "-z", "--", "."])?;
    for line in listed.stdout.split(|&b| b == 0) {
        let line = String::from_utf8_lossy(line);
        let Some((tag, path)) = line.split_once(' ') else {
            continue;
        };
        if !(tag == "S" || tag.chars().all(|c| c.is_ascii_lowercase())) {
            continue;
        }
        // Not on disk is what a sparse checkout does, and what is judged is then missing.
        let Ok(here) = std::fs::read(dir.join(path)) else {
            continue;
        };
        let held = git(dir, &["cat-file", "blob", &format!(":./{path}")])?;
        if !same_content(&held.stdout, &here) {
            out.review(
                "git",
                format!(
                    "`{path}` is hidden from git (assume-unchanged or skip-worktree) and is not on disk what the commits get: `git update-index --no-assume-unchanged --no-skip-worktree {path}`"
                ),
            );
        }
    }
    Ok(())
}
