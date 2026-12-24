//! The files of expected output that the tests read. Editing one changes what a test checks and
//! none of its text, so one that the base had must still be as it was. New ones are fine.

use super::context::Context;
use crate::guard::{self, Tracked};
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};

/// Folders that hold what tests read: cargo's, Go's habit, and where snapshot tools write.
const FOLDERS: &[&str] = &["tests", "testdata", "snapshots"];

fn watched(folder: &Path) -> bool {
    folder
        .components()
        .any(|c| matches!(c, Component::Normal(n) if FOLDERS.iter().any(|f| n == *f)))
}

/// Rust sources are not data: the text of the tests in them is compared on its own.
fn is_expected_output(file: &Path) -> bool {
    file.extension().is_none_or(|e| e != "rs") && file.parent().is_some_and(watched)
}

/// What `guard` judges by the base's contract: the known list, which a fix shrinks, the corpus,
/// the recorded answers and what the cases use. Read from the base, so that naming a file now does
/// not hide it.
fn judged_by_guard(ctx: &Context) -> Result<Vec<PathBuf>, String> {
    if ctx.skipped("guard").is_some() {
        return Ok(Vec::new());
    }
    let held = ctx.base.read(Path::new("riir.toml")).map_err(said)?;
    let text = held.map(|b| String::from_utf8_lossy(&b).into_owned());
    let file = text.and_then(|t| crate::contract::raw(&t).ok());
    Ok(file.map_or_else(Vec::new, |f| guard::judged(&ctx.dir, &f)))
}

fn said(e: anyhow::Error) -> String {
    format!("{e:#}")
}

#[derive(Default)]
pub(super) struct Compared {
    /// One line for each file of the base that was edited or is gone.
    pub changed: Vec<String>,
    /// One line for each file that could not be compared.
    pub unknown: Vec<String>,
    /// One of the changed files may hold the same: `git status` tells.
    pub unrecorded: bool,
}

/// Read after the tests ran, so a test that writes over what it compares with is seen too.
pub(super) fn compare(ctx: &Context) -> Result<Compared, String> {
    let skipped = judged_by_guard(ctx)?;
    let held: Vec<Tracked> = ctx.base.tracked(&watched).map_err(said)?;
    let files = held
        .iter()
        .filter(|f| is_expected_output(&f.path) && !skipped.iter().any(|s| f.path.starts_with(s)));
    let mut out = Compared::default();
    let mut plain = Vec::new();
    for file in files {
        if file.link {
            let what = guard::changed(&ctx.base, &ctx.dir, &file.path, &|_| false);
            out.changed.extend(what.map_err(said)?);
        } else {
            plain.push(file);
        }
    }
    let found = guard::compare_content(&ctx.dir, &ctx.base, &plain).map_err(said)?;
    out.unrecorded = !found.unrecorded.is_empty();
    out.changed.extend(found.changed.into_iter().map(|c| c.1));
    out.unknown.extend(found.unknown.into_iter().map(|u| u.1));
    let gone = found.gone;
    if !gone.is_empty() {
        let had: HashSet<&Path> = held.iter().map(|f| f.path.as_path()).collect();
        missing(ctx, &gone, &had, &mut out)?;
    }
    for line in &mut out.changed {
        line.push_str(": a file the tests may read, review it");
    }
    Ok(out)
}

/// Files that are gone, saying where one went when a new file under the watched folders has
/// what it had.
fn missing(
    ctx: &Context,
    gone: &[&Tracked],
    had: &HashSet<&Path>,
    out: &mut Compared,
) -> Result<(), String> {
    let args = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ];
    let listed = guard::piped(&ctx.dir, &args, Vec::new()).map_err(said)?;
    let text = String::from_utf8_lossy(&listed.stdout);
    let new: Vec<PathBuf> = text
        .split('\0')
        .map(Path::new)
        .filter(|p| is_expected_output(p) && !had.contains(p))
        .filter(|p| ctx.dir.join(p).is_file())
        .map(Path::to_path_buf)
        .collect();
    let paths: Vec<PathBuf> = new.iter().map(|p| ctx.dir.join(p)).collect();
    let mut now: HashMap<String, &Path> = guard::blob_ids(&ctx.base, &paths)
        .map_err(said)?
        .into_iter()
        .zip(&new)
        .filter_map(|(id, path)| Some((id?, path.as_path())))
        .collect();
    for file in gone {
        let shown = file.path.display();
        out.changed.push(match now.remove(&file.id) {
            Some(to) => format!("{shown} was renamed to {}", to.display()),
            None => format!("{shown} is gone"),
        });
    }
    Ok(())
}
