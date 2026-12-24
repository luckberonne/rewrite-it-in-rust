//! Is a path on disk still what the base had there? Links are compared as links, and then what
//! they lead to is compared too: a link that was not touched says nothing about its target.

use super::git::{Held, Snapshot};
use super::same_content;
use anyhow::Result;
use std::path::{Component, Path, PathBuf};

/// What differs between the base and now at `rel` (a file or a folder, relative to `dir`, the
/// contract's folder), in words, and `None` when nothing does. A file that is new is not a change
/// of what was there; one that is gone or edited is. `skip` names the files that are not compared.
pub fn changed(
    base: &Snapshot,
    dir: &Path,
    rel: &Path,
    skip: &dyn Fn(&Path) -> bool,
) -> Result<Option<String>> {
    look(base, dir, rel, skip, &mut Vec::new())
}

/// A name that a listing of the folder above leaves out.
fn hidden(path: &Path) -> bool {
    path.components()
        .any(|c| matches!(c, Component::Normal(n) if n.to_string_lossy().starts_with('.')))
}

/// Whether what `target` names was compared with one of `seen`, or is being compared.
fn covered(target: &Path, seen: &[PathBuf]) -> bool {
    seen.iter().any(|s| {
        target
            .strip_prefix(s)
            .is_ok_and(|rest| !hidden(rest) && !rest.starts_with(".."))
    })
}

fn look(
    base: &Snapshot,
    dir: &Path,
    rel: &Path,
    skip: &dyn Fn(&Path) -> bool,
    seen: &mut Vec<PathBuf>,
) -> Result<Option<String>> {
    seen.push(
        rel.components()
            .filter(|c| !matches!(c, Component::CurDir))
            .collect(),
    );
    for Held { path: file, link } in base.held(rel, hidden(rel))?.unwrap_or_default() {
        if skip(&file) {
            continue;
        }
        let here = dir.join(&file);
        let Some(was) = base.read(&file)? else {
            // A submodule: a commit of another repository, which has its files.
            continue;
        };
        let what = if link {
            link_changed(base, dir, &file, &was, skip, seen)?
        } else if here.is_symlink() {
            Some(format!(
                "{} was a file at the base and is a link now",
                file.display()
            ))
        } else {
            match std::fs::read(&here) {
                Ok(now) if same_content(&was, &now) => None,
                Ok(_) => Some(format!("{} was edited since the base", file.display())),
                Err(_) => Some(format!("{} is gone", file.display())),
            }
        };
        if what.is_some() {
            return Ok(what);
        }
    }
    Ok(None)
}

/// `was` is where the link led, as git stores it.
fn link_changed(
    base: &Snapshot,
    dir: &Path,
    file: &Path,
    was: &[u8],
    skip: &dyn Fn(&Path) -> bool,
    seen: &mut Vec<PathBuf>,
) -> Result<Option<String>> {
    let here = dir.join(file);
    let shown = file.display();
    match here.read_link() {
        Ok(now) if now.as_os_str().as_encoded_bytes() == was => {}
        Ok(now) => {
            return Ok(Some(format!(
                "{shown} is a link that leads to {} now, it led to {}",
                now.display(),
                String::from_utf8_lossy(was)
            )));
        }
        // Git for Windows writes a link as a file with the target in it, unless told otherwise.
        Err(_) if cfg!(windows) && std::fs::read(&here).is_ok_and(|now| now == was) => {}
        Err(_) if here.symlink_metadata().is_ok() => {
            return Ok(Some(format!(
                "{shown} was a link at the base and is not one now"
            )));
        }
        Err(_) => return Ok(Some(format!("{shown} is gone"))),
    }
    match base.follow(file)? {
        Some(target) if covered(&target, seen) => Ok(None),
        Some(target) if base.has(&target)? => look(base, dir, &target, skip, seen),
        // Nothing there now either: nobody can read through it.
        _ if !here.exists() => Ok(None),
        _ => Ok(Some(format!(
            "{shown} leads to {}, which the base does not have: nothing says it is what it was",
            String::from_utf8_lossy(was)
        ))),
    }
}
