//! The files of expected output that the tests read. Editing one changes what a test checks and
//! none of its text, so one that the base had must still be as it was. New ones are fine.

mod filtered;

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

/// What `guard` judges by the base's contract: the known list, which a fix shrinks, the corpus
/// and the recorded answers. Read from the base, so that naming a file now does not hide it.
fn judged_by_guard(ctx: &Context) -> Result<Vec<PathBuf>, String> {
    let held = ctx.base.read(Path::new("riir.toml")).map_err(said)?;
    let text = held.map(|b| String::from_utf8_lossy(&b).into_owned());
    let Some(file) = text.and_then(|t| crate::contract::raw(&t).ok()) else {
        return Ok(Vec::new());
    };
    let section = file.diff;
    Ok(section
        .inputs
        .into_iter()
        .chain(section.known)
        .chain(section.old_recorded)
        .map(|p| {
            p.components()
                .filter(|c| !matches!(c, Component::CurDir))
                .collect()
        })
        .collect())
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
}

/// Read after the tests ran, so a test that writes over what it compares with is seen too.
pub(super) fn compare(ctx: &Context) -> Result<Compared, String> {
    let skipped = judged_by_guard(ctx)?;
    let held: Vec<Tracked> = ctx.base.tracked(&watched).map_err(said)?;
    let files = held
        .iter()
        .filter(|f| is_expected_output(&f.path) && !skipped.iter().any(|s| f.path.starts_with(s)));
    let mut out = Compared::default();
    let mut gone = Vec::new();
    let mut present = Vec::new();
    for file in files {
        let here = ctx.dir.join(&file.path);
        let shown = file.path.display();
        if file.link {
            let what = guard::changed(&ctx.base, &ctx.dir, &file.path, &|_| false);
            out.changed.extend(what.map_err(said)?);
        } else if here.is_symlink() {
            let what = format!("{shown} was a file at the base and is a link now");
            out.changed.push(what);
        } else if here.is_file() {
            present.push(file);
        } else {
            gone.push(file);
        }
    }
    let paths: Vec<PathBuf> = present.iter().map(|f| ctx.dir.join(&f.path)).collect();
    let ids = blob_ids(ctx, &paths)?;
    let differ: Vec<&Tracked> = present
        .into_iter()
        .zip(ids)
        .filter(|(file, id)| id.as_deref() != Some(file.id.as_str()))
        .map(|(file, _)| file)
        .collect();
    filtered::judge(ctx, &differ, &mut out)?;
    if !gone.is_empty() {
        let had: HashSet<&Path> = held.iter().map(|f| f.path.as_path()).collect();
        missing(ctx, &gone, &had, &mut out)?;
    }
    for line in &mut out.changed {
        line.push_str(": a file the tests may read, review it");
    }
    Ok(out)
}

/// The id git would give each file as it is on disk, with no filter run; `None` for one that
/// cannot be asked about, which is then compared byte by byte.
fn blob_ids(ctx: &Context, paths: &[PathBuf]) -> Result<Vec<Option<String>>, String> {
    let askable = |p: &&PathBuf| !p.as_os_str().as_encoded_bytes().contains(&b'\n');
    let mut input = Vec::new();
    for path in paths.iter().filter(askable) {
        input.extend_from_slice(path.as_os_str().as_encoded_bytes());
        input.push(b'\n');
    }
    let args = ["hash-object", "--no-filters", "--stdin-paths"];
    let out = guard::piped(ctx.base.top(), &args, input).map_err(said)?;
    if !out.status.success() {
        return Err("git could not hash the files the tests read".into());
    }
    let text = String::from_utf8_lossy(&out.stdout);
    let mut lines = text.lines().map(String::from);
    Ok(paths
        .iter()
        .map(|p| askable(&p).then(|| lines.next()).flatten())
        .collect())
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
    let mut now: HashMap<String, &Path> = blob_ids(ctx, &paths)?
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
