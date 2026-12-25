//! `[diff] cwd = "fresh"`: every run of every program starts in a new directory of its own.
//!
//! The directory is the `{out}` of the run, so what the programs leave in it is compared like any
//! other written file. A `fixture` is copied into it first and never modified. The project is
//! `{root}`: a command that needs a file of the project has to say so, because the working
//! directory is no longer the project.

use super::exec::at;
use super::{CaseSpec, DiffOptions};
use crate::sha256::sha256;
use anyhow::{Context, Result, bail};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The project, in a command.
pub(super) const ROOT: &str = "{root}";

/// How a shell reads the variable that holds the project. Quoted: the path may have spaces.
#[cfg(not(windows))]
pub(super) const ROOT_VAR: &str = "\"$RIIR_ROOT\"";
#[cfg(windows)]
pub(super) const ROOT_VAR: &str = "\"%RIIR_ROOT%\"";

/// The project as an absolute path: the directory of the contract, or where `cargo riir` runs.
pub(super) fn root(opts: &DiffOptions) -> PathBuf {
    let dir = opts.dir.clone().unwrap_or_default();
    std::path::absolute(&dir).unwrap_or(dir)
}

/// The directory copied into the one of a case, if it has one.
pub(super) fn fixture_of<'a>(case: &'a CaseSpec, opts: &'a DiffOptions) -> Option<&'a Path> {
    case.fixture.as_deref().or(opts.fixture.as_deref())
}

/// What is wrong with the contract before any run starts.
pub(super) fn check(opts: &DiffOptions, cases: &[CaseSpec]) -> Result<()> {
    if !opts.fresh {
        let names = [opts.fixture.is_some()]
            .into_iter()
            .chain(cases.iter().map(|c| c.fixture.is_some()));
        if names.into_iter().any(|set| set) {
            bail!("`fixture` needs `cwd = \"fresh\"`: it is copied into the directory of each run");
        }
        return Ok(());
    }
    if !opts.files.compare.is_empty() {
        bail!(
            "[diff.files] compare and `cwd = \"fresh\"` don't go together: every file the programs \
             write in their directory is compared already"
        );
    }
    let dir = opts.dir.as_deref();
    let fixtures = opts
        .fixture
        .iter()
        .chain(cases.iter().filter_map(|c| c.fixture.as_ref()));
    for fixture in fixtures {
        if !at(dir, fixture).is_dir() {
            bail!("fixture `{}` is not a directory", fixture.display());
        }
    }
    let prepared = |case: &CaseSpec| {
        let before = case.before.as_ref().or(opts.before.as_ref());
        before.is_some_and(|line| !line.trim().is_empty())
    };
    let all_prepared = !cases.is_empty() && cases.iter().all(prepared);
    for (what, template) in [("old", &opts.old), ("new", &opts.new)] {
        relative_paths(what, template, opts, None, all_prepared)?;
    }
    for case in cases {
        let what = format!("case `{}`", case.name);
        let fixture = fixture_of(case, opts);
        relative_paths(&what, &case.args, opts, fixture, prepared(case))?;
    }
    Ok(())
}

/// A word that looks like a path of the project. The run starts in an empty directory, so two
/// programs that can't find it would fail the same way and match: say so before they do.
pub(super) fn relative_paths(
    who: &str,
    line: &str,
    opts: &DiffOptions,
    fixture: Option<&Path>,
    prepared: bool,
) -> Result<()> {
    let dir = opts.dir.as_deref();
    for word in line.split_whitespace() {
        let word = word.trim_matches(['"', '\'']);
        let plain = !word.is_empty()
            && !word.starts_with(['-', '/', '$', '{', '~'])
            && !word.contains(['{', '$', '*', '=', ':'])
            && !Path::new(word).has_root()
            // The directory of the run itself, which `before` has filled.
            && !(prepared && matches!(word, "." | "./"));
        if !plain || !(word.contains(['/', '\\']) || word.contains('.')) {
            continue;
        }
        let here = at(dir, Path::new(word));
        let in_fixture = fixture.is_some_and(|f| at(dir, f).join(word).exists());
        if here.exists() && !in_fixture {
            bail!(
                "{who} uses `{word}`, a path of the project, but every run starts in an empty \
                 directory where it does not exist. Write `{ROOT}/{}`",
                word.trim_start_matches("./")
            );
        }
    }
    Ok(())
}

/// Copy a directory tree. Symbolic links stay links; nothing is ever written to `from`.
pub(super) fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let (source, target) = (entry.path(), to.join(entry.file_name()));
        let meta = fs::symlink_metadata(&source)?;
        if meta.is_dir() {
            fs::create_dir(&target)?;
            copy_tree(&source, &target)?;
            fs::set_permissions(&target, meta.permissions())?;
        } else if meta.is_symlink() {
            link(&fs::read_link(&source)?, &target)?;
        } else {
            fs::copy(&source, &target)?;
        }
    }
    Ok(())
}

#[cfg(unix)]
fn link(to: &Path, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(to, at)
}

#[cfg(not(unix))]
fn link(_to: &Path, at: &Path) -> io::Result<()> {
    Err(io::Error::other(format!(
        "{} is a symbolic link, which this system can't copy",
        at.display()
    )))
}

/// Take out of `work` what is still as the fixture had it: only what a program wrote, changed or
/// deleted tells the two apart.
pub(super) fn prune_unchanged(work: &Path, fixture: &Path) {
    let Ok(entries) = fs::read_dir(fixture) else {
        return;
    };
    for entry in entries.flatten() {
        let (original, now) = (entry.path(), work.join(entry.file_name()));
        let (Ok(a), Ok(b)) = (fs::symlink_metadata(&original), fs::symlink_metadata(&now)) else {
            continue;
        };
        if a.is_dir() && b.is_dir() {
            prune_unchanged(&now, &original);
            // Empty and still as it was: a program that made it would have no files in it either.
            if a.permissions() == b.permissions()
                && fs::read_dir(&now).is_ok_and(|mut d| d.next().is_none())
            {
                let _ = fs::remove_dir(&now);
            }
        } else {
            let file = a.is_file() && b.is_file() && same_file(&original, &now, &a, &b);
            let link = a.is_symlink()
                && b.is_symlink()
                && fs::read_link(&original).ok() == fs::read_link(&now).ok();
            if file || link {
                let _ = fs::remove_file(&now);
            }
        }
    }
}

fn same_file(a: &Path, b: &Path, meta_a: &fs::Metadata, meta_b: &fs::Metadata) -> bool {
    meta_a.len() == meta_b.len()
        && meta_a.permissions() == meta_b.permissions()
        && fs::read(a).ok() == fs::read(b).ok()
}

/// What the fixture holds, in one line, for a recording to notice when it changes.
pub(super) fn digest(dir: &Path) -> Result<String> {
    let mut lines = Vec::new();
    list(dir, Path::new(""), &mut lines)?;
    lines.sort();
    Ok(sha256(lines.join("\n").as_bytes()))
}

fn list(base: &Path, below: &Path, out: &mut Vec<String>) -> Result<()> {
    let here = base.join(below);
    for entry in fs::read_dir(&here).with_context(|| format!("cannot read {}", here.display()))? {
        let entry = entry?;
        let path = below.join(entry.file_name());
        let meta = fs::symlink_metadata(entry.path())?;
        let shown = path.to_string_lossy();
        if meta.is_dir() {
            out.push(format!("dir {shown}"));
            list(base, &path, out)?;
        } else if meta.is_symlink() {
            out.push(format!(
                "link {shown} {}",
                fs::read_link(entry.path())?.display()
            ));
        } else {
            let data = fs::read(entry.path())
                .with_context(|| format!("cannot read {}", entry.path().display()))?;
            out.push(format!("file {shown} {}", sha256(&data)));
        }
    }
    Ok(())
}
