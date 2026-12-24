//! The files the cases use: fixtures, `stdin`, `input` and what the arguments name. Emptying one
//! after the pin changes what a case checks and none of the contract's text.

use super::base::Source;
use super::content;
use super::git::{Snapshot, Tracked};
use super::{Verdict, changed};
use crate::contract::{Cwd, File, Section};
use anyhow::Result;
use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

/// A path that the base contract has the cases use, and the key that says so.
pub struct Use {
    pub path: PathBuf,
    key: &'static str,
    by: String,
    /// A word of a command that may name a folder of the project's sources too.
    word: bool,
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

/// The words of a command as a shell splits them, without the ones it writes to.
fn words(command: &str) -> Vec<String> {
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
    let mut written = false;
    let mut read = Vec::new();
    for word in all.into_iter().filter(|w| !w.is_empty()) {
        if matches!(word.as_str(), ">" | "-o" | "--output") {
            written = true;
        } else if std::mem::take(&mut written) || word.starts_with("--output=") {
        } else if let Some((option, value)) = word.split_once('=') {
            read.push(value.to_string());
            if !option.starts_with('-') {
                read.push(word);
            }
        } else {
            read.push(word);
        }
    }
    read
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
    let mut add = |path: Option<PathBuf>, key, by: String, word| {
        all.extend(path.map(|path| Use {
            path,
            key,
            by,
            word,
        }));
    };
    let fixture = section.fixture.as_deref().and_then(|p| below(dir, p));
    add(fixture, "[diff] fixture", "the fixture".into(), false);
    for word in section.before.iter().flat_map(|b| words(b)) {
        let path = named(dir, &word, fresh);
        add(path, "[diff] before", "`before`".into(), true);
    }
    const KEY: &str = "[[diff.case]]";
    for case in section.cases.iter().filter(|c| !own.contains(&c.name)) {
        let name = &case.name;
        for (what, path) in [
            ("fixture", &case.fixture),
            ("stdin", &case.stdin),
            ("input", &case.input),
        ] {
            let path = path.as_deref().and_then(|p| below(dir, p));
            add(path, KEY, format!("`{what}` of case `{name}`"), false);
        }
        let commands = std::iter::once(("args", &case.args))
            .chain(case.before.iter().map(|b| ("before", b)))
            .chain(case.steps.iter().map(|s| ("steps", s)));
        for (what, command) in commands {
            for word in words(command) {
                let by = format!("`{what}` of case `{name}`");
                add(named(dir, &word, fresh), KEY, by, true);
            }
        }
    }
    all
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
            let old = section.old.iter().flat_map(|c| words(c));
            original.extend(old.filter_map(|w| named(dir, &w, false)));
        }
        Self { judged, original }
    }

    fn has(&self, used: &Use, file: &Path) -> bool {
        let rust = used.word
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

/// Say which of the files the cases use are not what the base had.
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
    let tracked = snapshot.tracked(&|p| {
        used.iter()
            .any(|u| u.path.starts_with(p) || p.starts_with(&u.path))
    })?;
    let mut seen = BTreeSet::new();
    for one in &used {
        judge_one(snapshot, dir, one, &tracked, &elsewhere, &mut seen, out)?;
    }
    Ok(())
}

/// The files of one use, each reported once for the whole contract.
fn judge_one(
    base: &Snapshot,
    dir: &Path,
    used: &Use,
    tracked: &[Tracked],
    elsewhere: &Elsewhere,
    seen: &mut BTreeSet<PathBuf>,
    out: &mut Verdict,
) -> Result<()> {
    // A link on the way there stands for what was named.
    let through = tracked
        .iter()
        .find(|f| f.link && used.path.starts_with(&f.path));
    let path = through.map_or(used.path.as_path(), |f| f.path.as_path());
    let (links, files): (Vec<&Tracked>, Vec<&Tracked>) = tracked
        .iter()
        .filter(|f| f.path.starts_with(path))
        .filter(|f| !elsewhere.has(used, &f.path) && !seen.contains(&f.path))
        .partition(|f| f.link);
    let mut found = content::compare(dir, base, &files)?;
    for gone in &found.gone {
        let what = format!("{} is gone", gone.path.display());
        found.changed.push((gone.path.clone(), what));
    }
    // Links, and what is beside the contract's folder, are followed as inputs are.
    let skip = |f: &Path| elsewhere.has(used, f) || seen.contains(f);
    let mut others: Vec<&Path> = links.iter().map(|f| f.path.as_path()).collect();
    if path.starts_with("..") && base.has(path)? {
        others.push(path);
    }
    for other in others {
        if let Some(what) = changed(base, dir, other, &skip)? {
            found.changed.push((other.to_path_buf(), what));
        }
    }
    seen.extend(files.iter().chain(&links).map(|f| f.path.clone()));
    let by = &used.by;
    for (_, what) in found.changed {
        out.review(used.key, format!("{by}: {what}"));
    }
    for (_, what) in found.unknown {
        out.note(format!("{by}: {what}"));
    }
    Ok(())
}
