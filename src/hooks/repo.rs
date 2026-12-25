//! Which repository a `git` of a command works in: what it does to another one is not the
//! migration's business.

use super::guarded::{Protected, real, resolve};
use super::shell::base;
use std::path::{Path, PathBuf};

/// The folder `git` works in: `cwd`, moved by each `-C`.
pub(super) fn git_dir(words: &[String], cwd: &Path) -> (PathBuf, bool) {
    let mut dir = cwd.to_path_buf();
    let mut moved = false;
    let mut options = words.iter().skip_while(|w| base(w) != "git").skip(1);
    while let Some(w) = options.next() {
        match w.as_str() {
            "-C" => {
                if let Some(to) = options.next() {
                    dir = resolve(&dir, to);
                    moved = true;
                }
            }
            "-c" | "--git-dir" | "--work-tree" | "--namespace" => {
                options.next();
            }
            o if o.starts_with('-') => {}
            _ => break,
        }
    }
    (dir, moved)
}

/// The work trees a command gives to `git`, seen from `dir`: by option, configuration or variable.
pub(super) fn work_trees(words: &[String], dir: &Path) -> Vec<PathBuf> {
    let mut trees = Vec::new();
    for (at, word) in words.iter().enumerate() {
        let tree = match word.split_once('=') {
            _ if word == "--work-tree" => words.get(at + 1).map(String::as_str),
            Some((key, value))
                if key == "--work-tree"
                    || key == "GIT_WORK_TREE"
                    || key.eq_ignore_ascii_case("core.worktree") =>
            {
                Some(value)
            }
            _ => None,
        };
        trees.extend(tree.map(|tree| resolve(dir, tree)));
    }
    trees
}

/// The repository that holds `dir`.
fn repository(dir: &Path) -> Option<&Path> {
    dir.ancestors().find(|d| d.join(".git").exists())
}

/// Where the repository at `top` keeps its stash and branches: a linked worktree shares them.
fn store(top: &Path) -> PathBuf {
    let dot = top.join(".git");
    let Ok(text) = std::fs::read_to_string(&dot) else {
        return real(&dot);
    };
    let Some(own) = text.strip_prefix("gitdir:") else {
        return real(&dot);
    };
    let own = top.join(own.trim());
    match std::fs::read_to_string(own.join("commondir")) {
        Ok(common) => resolve(&own, common.trim()),
        Err(_) => real(&own),
    }
}

/// Whether this `git` is seen to work in a repository that is not the project's. `sure` says
/// that the folder of the session can be followed through the command.
pub(super) fn elsewhere(words: &[String], cwd: &Path, sure: bool, p: &Protected) -> bool {
    // `--git-dir=…` too, and the work tree given as configuration.
    let told = |w: &String| {
        w.starts_with("GIT_")
            || w.starts_with("--git-dir")
            || w.starts_with("--work-tree")
            || w.to_ascii_lowercase().contains("core.worktree=")
    };
    if words.iter().any(told) {
        return false;
    }
    let (dir, moved) = git_dir(words, cwd);
    let written = words
        .windows(2)
        .any(|w| w[0] == "-C" && Path::new(&w[1]).is_absolute());
    // The session's folder may reach the project through a link, as a temporary folder of macOS
    // does: the project's is compared as the place it is.
    let dir = real(&dir);
    (sure || (moved && written))
        && dir.is_dir()
        && !dir.starts_with(&p.root)
        && repository(&dir)
            .is_some_and(|there| repository(&p.root).is_none_or(|ours| store(there) != store(ours)))
}
