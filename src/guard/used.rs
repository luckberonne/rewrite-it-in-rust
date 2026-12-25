//! The files the cases use: fixtures, `stdin`, `input` and what the arguments name. Emptying one
//! after the pin, or adding one to a fixture, changes what a case checks and none of the
//! contract's text.

mod added;

use super::base::Source;
use super::content;
use super::git::{Snapshot, Tracked};
use super::{Verdict, Way, changed};
use crate::contract::{Cwd, File, Section};
use anyhow::Result;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path, PathBuf};

/// A path that the base contract has the cases use, and the key that says so.
pub struct Use {
    pub path: PathBuf,
    key: &'static str,
    by: String,
    kind: Kind,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// A directory copied into each run: what is new in it is seen by the programs too.
    Fixture,
    /// `stdin` or `input`.
    File,
    /// A word of a command, which may name a folder of the project's sources.
    Word,
}

/// What of a path `guard` does not judge here: what other rules of it do, and the original.
struct Elsewhere {
    /// Judged with the corpus, the known list or the recording; or the unit's own.
    judged: Vec<PathBuf>,
    /// The original: `gate` compares it as sources.
    original: Vec<PathBuf>,
}

/// The path below the contract's folder that `text` names, `None` for one that names none: empty,
/// the folder itself or one above it.
fn below(dir: &Path, text: &Path) -> Option<PathBuf> {
    let text = if text.is_absolute() {
        text.strip_prefix(dir).ok()?
    } else {
        text
    };
    let mut path = PathBuf::new();
    for part in text.components() {
        match part {
            Component::Normal(p) => path.push(p),
            Component::CurDir => {}
            Component::ParentDir => {
                if !matches!(path.components().next_back(), Some(Component::Normal(_))) {
                    path.push("..");
                } else {
                    path.pop();
                }
            }
            _ => return None,
        }
    }
    path.components()
        .any(|c| matches!(c, Component::Normal(_)))
        .then_some(path)
}

/// The words of a command as a shell splits them: those it reads, and those it writes to.
fn words(command: &str) -> (Vec<String>, Vec<String>) {
    let mut all = Vec::new();
    let mut word = String::new();
    let mut quote = None;
    for c in command.chars() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (Some(_), c) => word.push(c),
            (None, '\'' | '"') => quote = Some(c),
            (None, c) if c.is_whitespace() || "|;&()<".contains(c) => {
                all.push(std::mem::take(&mut word));
            }
            (None, '>') => {
                all.push(std::mem::take(&mut word));
                all.push(">".to_string());
            }
            (None, c) => word.push(c),
        }
    }
    all.push(word);
    let mut next_is_written = false;
    let (mut read, mut written) = (Vec::new(), Vec::new());
    for word in all.into_iter().filter(|w| !w.is_empty()) {
        if matches!(word.as_str(), ">" | "-o" | "--output") {
            next_is_written = true;
        } else if std::mem::take(&mut next_is_written) {
            written.push(word);
        } else if let Some(path) = word.strip_prefix("--output=") {
            written.push(path.to_string());
        } else if let Some((option, value)) = word.split_once('=') {
            read.push(value.to_string());
            if !option.starts_with('-') {
                read.push(word);
            }
        } else {
            read.push(word);
        }
    }
    (read, written)
}

/// The path a word of a command names. With `cwd = "fresh"` the command starts in a directory of
/// its own, where only `{root}` leads to the project.
fn named(dir: &Path, word: &str, fresh: bool) -> Option<PathBuf> {
    let rest = word.strip_prefix("{root}/");
    let text = rest.unwrap_or(word);
    if text.starts_with(['-', ':']) || text.contains(['{', '\n', '\0']) {
        return None;
    }
    if fresh && rest.is_none() && !Path::new(text).is_absolute() {
        return None;
    }
    below(dir, Path::new(text))
}

/// Everything the cases of `section` use, without the cases in `own`.
fn uses(dir: &Path, section: &Section, own: &BTreeSet<String>) -> Vec<Use> {
    let fresh = section.cwd == Some(Cwd::Fresh);
    let mut all = Vec::new();
    let mut add = |path: Option<PathBuf>, key, by: String, kind| {
        all.extend(path.map(|path| Use {
            path,
            key,
            by,
            kind,
        }));
    };
    let fixture = section.fixture.as_deref().and_then(|p| below(dir, p));
    add(
        fixture,
        "[diff] fixture",
        "the fixture".into(),
        Kind::Fixture,
    );
    for word in section.before.iter().flat_map(|b| words(b).0) {
        let path = named(dir, &word, fresh);
        add(path, "[diff] before", "`before`".into(), Kind::Word);
    }
    const KEY: &str = "[[diff.case]]";
    for case in section.cases.iter().filter(|c| !own.contains(&c.name)) {
        let name = &case.name;
        for (what, path, kind) in [
            ("fixture", &case.fixture, Kind::Fixture),
            ("stdin", &case.stdin, Kind::File),
            ("input", &case.input, Kind::File),
        ] {
            let path = path.as_deref().and_then(|p| below(dir, p));
            add(path, KEY, format!("`{what}` of case `{name}`"), kind);
        }
        let commands = std::iter::once(("args", &case.args))
            .chain(case.before.iter().map(|b| ("before", b)))
            .chain(case.steps.iter().map(|s| ("steps", s)));
        for (what, command) in commands {
            for word in words(command).0 {
                let by = format!("`{what}` of case `{name}`");
                add(named(dir, &word, fresh), KEY, by, Kind::Word);
            }
        }
    }
    all
}

/// The files of the project that a command of the contract writes: a run leaves them there.
fn written(dir: &Path, section: &Section) -> BTreeSet<PathBuf> {
    let commands = section
        .old
        .iter()
        .chain(&section.new)
        .chain(&section.before);
    let cases = section.cases.iter().flat_map(|c| {
        std::iter::once(&c.args)
            .chain(c.before.iter())
            .chain(c.steps.iter())
    });
    commands
        .chain(cases)
        .flat_map(|c| words(c).1)
        .filter_map(|w| named(dir, &w, false))
        .collect()
}

impl Elsewhere {
    fn of(dir: &Path, file: &File, own: &BTreeSet<PathBuf>) -> Self {
        let section = &file.diff;
        let below = |p: &PathBuf| below(dir, p);
        let mut judged: Vec<PathBuf> = section
            .inputs
            .iter()
            .chain(&section.old_recorded)
            .filter_map(below)
            .collect();
        judged.push(
            section
                .known
                .clone()
                .unwrap_or_else(|| PathBuf::from(super::tables::DEFAULT_KNOWN)),
        );
        judged.extend(own.iter().cloned());
        let mut original: Vec<PathBuf> = section.old_sources.iter().filter_map(below).collect();
        original.extend(
            file.gate
                .original
                .iter()
                .map(PathBuf::from)
                .filter_map(|p| below(&p)),
        );
        // Where neither says what the original is, the words of its command do.
        if original.is_empty() {
            let old = section.old.iter().flat_map(|c| words(c).0);
            original.extend(old.filter_map(|w| named(dir, &w, false)));
        }
        Self { judged, original }
    }

    fn has(&self, used: &Use, file: &Path) -> bool {
        let rust = used.kind == Kind::Word
            && file != used.path
            && file.extension().is_some_and(|e| e == "rs")
            && ["src", "tests", "benches", "examples"]
                .iter()
                .any(|f| file.starts_with(f));
        rust || self
            .judged
            .iter()
            .chain(&self.original)
            .any(|p| file.starts_with(p))
    }
}

/// The paths whose files `guard` compares for the base contract, beside the corpus.
pub(crate) fn judged(dir: &Path, contract: &File) -> Vec<PathBuf> {
    let elsewhere = Elsewhere::of(dir, contract, &BTreeSet::new());
    let used = uses(dir, &contract.diff, &BTreeSet::new());
    let paths = used.into_iter().map(|u| u.path);
    let paths = paths.filter(|p| !elsewhere.original.iter().any(|o| p.starts_with(o)));
    let mut all = elsewhere.judged;
    all.extend(paths);
    all
}

/// Say which of the programs that judge the port are not what the base had: the drivers, the
/// generator and what they import. The contract names them in its commands, so their text can
/// change while the contract's does not.
pub(super) fn programs(source: &Source, dir: &Path, base: &File, out: &mut Verdict) -> Result<()> {
    let Source::Git(snapshot, _) = source else {
        return Ok(());
    };
    // Not what submodules hold, which may not be checked out here.
    let names = snapshot.own_files()?;
    let known = names.iter().map(String::as_str).collect();
    let read = |rel: &str| {
        let held = snapshot.read(Path::new(rel)).ok().flatten();
        String::from_utf8_lossy(&held.unwrap_or_default()).into_owned()
    };
    // What the contract calls the original is what `gate` compares as sources.
    let section = &base.diff;
    let original: Vec<PathBuf> = section
        .old_sources
        .iter()
        .cloned()
        .chain(base.gate.original.iter().map(PathBuf::from))
        .filter_map(|p| below(dir, &p))
        .collect();
    let written = written(dir, section);
    for (program, new_side) in crate::scan::judge_programs(base, &known, &read) {
        let path = PathBuf::from(&program);
        if original.iter().any(|o| path.starts_with(o)) || written.contains(&path) {
            continue;
        }
        let said = |f: &super::Finding| f.file.as_ref().is_some_and(|(at, _)| *at == path);
        if out.own.files.contains(&path) || out.findings.iter().any(said) {
            continue;
        }
        if let Some(what) = changed(snapshot, dir, &path, &|_| false)? {
            let what = format!("a command of the contract runs it, or what it imports: {what}");
            let way = if new_side { Way::Keep } else { Way::Restore };
            out.review_file(PROGRAMS, what, path, way);
        }
    }
    Ok(())
}

/// The key of the findings of `programs`.
pub(crate) const PROGRAMS: &str = "programs";

/// Say which of the files the cases use are not what the base had, and what the fixtures have
/// that it did not.
pub(super) fn compare(source: &Source, dir: &Path, base: &File, out: &mut Verdict) -> Result<()> {
    let used = uses(dir, &base.diff, &out.own.cases);
    if used.is_empty() {
        return Ok(());
    }
    let Source::Git(snapshot, _) = source else {
        out.note("the base is a file: what the cases use was not compared (give a git ref)".into());
        return Ok(());
    };
    let elsewhere = Elsewhere::of(dir, base, &out.own.files);
    let listed = snapshot.tracked(&|p| {
        used.iter()
            .any(|u| u.path.starts_with(p) || p.starts_with(&u.path))
    })?;
    let tracked: BTreeMap<&Path, &Tracked> = listed.iter().map(|f| (f.path.as_path(), f)).collect();
    let picked = pick(snapshot, dir, &used, &tracked, &elsewhere, out)?;
    contents(snapshot, dir, &used, &picked, out)?;
    new_in_fixtures(
        snapshot,
        dir,
        &used,
        &written(dir, &base.diff),
        &elsewhere,
        out,
    )
}

/// The files to compare by content, each with the first use of it. Links, and what is beside the
/// contract's folder, are followed here as inputs are.
fn pick<'a>(
    base: &Snapshot,
    dir: &Path,
    used: &[Use],
    tracked: &BTreeMap<&Path, &'a Tracked<'a>>,
    elsewhere: &Elsewhere,
    out: &mut Verdict,
) -> Result<Vec<(usize, &'a Tracked<'a>)>> {
    let mut seen = BTreeSet::new();
    let mut picked = Vec::new();
    for (i, one) in used.iter().enumerate() {
        // A link on the way there stands for what was named.
        let through = one
            .path
            .ancestors()
            .find(|a| tracked.get(a).is_some_and(|f| f.link));
        let path = through.unwrap_or(&one.path);
        let mut others = Vec::new();
        let under = tracked
            .range(path..)
            .take_while(|(p, _)| p.starts_with(path));
        for (&at, &file) in under {
            if elsewhere.has(one, at) || !seen.insert(at.to_path_buf()) {
                continue;
            }
            if file.link {
                others.push(at.to_path_buf());
            } else {
                picked.push((i, file));
            }
        }
        if path.starts_with("..") && base.has(path)? {
            others.push(path.to_path_buf());
        }
        for other in others {
            let skip = |f: &Path| f != other && (elsewhere.has(one, f) || seen.contains(f));
            if let Some(what) = changed(base, dir, &other, &skip)? {
                let what = format!("{}: {what}", one.by);
                out.review_file(one.key, what, other, Way::Restore);
            }
        }
    }
    Ok(picked)
}

/// Compare the picked files, all at once.
fn contents(
    base: &Snapshot,
    dir: &Path,
    used: &[Use],
    picked: &[(usize, &Tracked)],
    out: &mut Verdict,
) -> Result<()> {
    let files: Vec<&Tracked> = picked.iter().map(|p| p.1).collect();
    let found = content::compare(dir, base, &files)?;
    let first: BTreeMap<&Path, &Use> = picked
        .iter()
        .map(|&(i, f)| (f.path.as_path(), &used[i]))
        .collect();
    let mut all: Vec<(PathBuf, String, Way)> = Vec::new();
    for gone in &found.gone {
        let what = format!("{} is gone", gone.path.display());
        all.push((gone.path.clone(), what, Way::Restore));
    }
    for (path, what) in found.changed {
        let way = if found.unrecorded.contains(&path) {
            Way::Refresh
        } else {
            Way::Restore
        };
        all.push((path, what, way));
    }
    for (path, what, way) in all {
        if let Some(one) = first.get(path.as_path()) {
            out.review_file(one.key, format!("{}: {what}", one.by), path, way);
        }
    }
    for (path, what) in found.unknown {
        if let Some(one) = first.get(path.as_path()) {
            out.note(format!("{}: {what}", one.by));
        }
    }
    Ok(())
}

/// What a fixture has now that the base did not: the programs see it in their directory.
fn new_in_fixtures(
    base: &Snapshot,
    dir: &Path,
    used: &[Use],
    written: &BTreeSet<PathBuf>,
    elsewhere: &Elsewhere,
    out: &mut Verdict,
) -> Result<()> {
    let mut walked = BTreeSet::new();
    let mut ignored = added::Ignored::new(base);
    for one in used.iter().filter(|u| u.kind == Kind::Fixture) {
        if !walked.insert(&one.path) {
            continue;
        }
        for path in added::below(base, dir, &one.path, &mut ignored)? {
            if written.contains(&path) || elsewhere.has(one, &path) {
                continue;
            }
            let what = format!(
                "{}: {} was added to the fixture since the base",
                one.by,
                path.display()
            );
            out.review_file(one.key, what, path, Way::Remove);
        }
    }
    Ok(())
}
