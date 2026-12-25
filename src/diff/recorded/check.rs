//! Whether a recording still stands for the original, under the contract as it is now.
//!
//! What changes the answer of the original has to be the same: the command, and the arguments, the
//! environment and the files of each case. And the cases have to be the same ones: a missing one was
//! never compared, and an extra one is no longer compared. Nothing is run when something doesn't fit.
//! The rules of the comparison (`replace`, `stderr`, tolerances, `ignore`) can change freely.

use super::Recording;
use super::format::{Case, Source};
use crate::diff::cases::{clean, collect_inputs};
use crate::diff::exec::at;
use crate::diff::fresh;
use crate::diff::select::glob;
use crate::diff::watch::CACHES;
use crate::diff::{CaseSpec, DiffOptions};
use crate::sha256::sha256;
use anyhow::{Context, Result, bail};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

fn source(dir: Option<&Path>, path: &Path) -> Result<Source> {
    Ok(Source {
        path: clean(&path.display().to_string()),
        sha256: sha256(&read(dir, path)?),
    })
}

/// A case as a recording describes it, before it runs.
pub(super) fn describe(case: &CaseSpec, opts: &DiffOptions) -> Result<Case> {
    let dir = opts.dir.as_deref();
    let source = |path| source(dir, path);
    Ok(Case {
        name: clean(&case.name),
        args: case.args.clone(),
        input: case.input.as_deref().map(source).transpose()?,
        stdin: case.stdin.as_deref().map(source).transpose()?,
        fixture: fixture_digest(case, opts)?,
        before: crate::diff::steps::before_of(case, opts).cloned(),
        steps: case.steps.clone(),
        env: case.env.iter().cloned().collect(),
        unset: case.unset.clone(),
        exit: None,
        signal: None,
    })
}

/// The files the directory of each run starts with, if the contract has any.
fn fixture_digest(case: &CaseSpec, opts: &DiffOptions) -> Result<Option<String>> {
    let Some(fixture) = fresh::fixture_of(case, opts).filter(|_| opts.fresh) else {
        return Ok(None);
    };
    fresh::digest(&at(opts.dir.as_deref(), fixture)).map(Some)
}

fn read(dir: Option<&Path>, path: &Path) -> Result<Vec<u8>> {
    std::fs::read(at(dir, path)).with_context(|| format!("cannot read {}", path.display()))
}

/// `[diff.files] compare`, as a recording writes it.
pub(super) fn compared_files(opts: &DiffOptions) -> Vec<String> {
    let mut files: Vec<String> = opts
        .files
        .compare
        .iter()
        .map(|path| clean(&path.display().to_string()))
        .collect();
    files.sort();
    files
}

/// The files of `old_sources`, as a recording writes them.
pub(super) fn sources(opts: &DiffOptions) -> Result<Vec<Source>> {
    let dir = opts.dir.as_deref();
    if let Some(gone) = opts.old_sources.iter().find(|p| !at(dir, p).exists()) {
        bail!(
            "old_sources: `{}` is not there. If the original is gone for good, take `old_sources` out of \
             riir.toml: its recording is still good",
            gone.display()
        );
    }
    let mut found = BTreeSet::new();
    for named in &opts.old_sources {
        let root = at(dir, named);
        let files = collect_inputs(std::slice::from_ref(&root))
            .with_context(|| format!("old_sources: `{}`", clean(&named.display().to_string())))?;
        let before = found.len();
        // Running the original writes in the caches. One that the contract names is part of it.
        found.extend(files.into_iter().filter(|file| {
            let mut below = file.strip_prefix(&root).unwrap_or(file).iter();
            !below.any(|part| CACHES.iter().any(|cache| part == *cache))
        }));
        if found.len() == before && !found.iter().any(|file| file.starts_with(&root)) {
            bail!(
                "old_sources: `{}`: no input files found, but for caches",
                named.display()
            );
        }
    }
    found
        .iter()
        .map(|file| dir.and_then(|d| file.strip_prefix(d).ok()).unwrap_or(file))
        .map(|file| source(dir, file))
        .collect()
}

/// What changed in the original since `then`, one line for each kind of change.
pub(super) fn source_changes(then: &[Source], opts: &DiffOptions) -> Result<Vec<String>> {
    let mut changes = Changes::default();
    let now = sources(opts)?;
    if then.is_empty() && !now.is_empty() {
        changes.everywhere(
            "it was made without `old_sources`, so nobody knows if the original is the same"
                .to_string(),
        );
    } else if !now.is_empty() {
        let old: HashMap<&str, &Source> = then.iter().map(|s| (s.path.as_str(), s)).collect();
        let new: HashSet<&str> = now.iter().map(|s| s.path.as_str()).collect();
        for file in &now {
            let Some(before) = old.get(file.path.as_str()) else {
                changes.add("the original has a new file".to_string(), &file.path);
                continue;
            };
            if file.sha256 == before.sha256 {
                continue;
            }
            let data = read(opts.dir.as_deref(), Path::new(&file.path))?;
            let what = if only_line_endings(&data, before) {
                line_endings_changed("original")
            } else {
                "the original changed after it was recorded".to_string()
            };
            changes.add(what, &file.path);
        }
        for gone in then.iter().filter(|s| !new.contains(s.path.as_str())) {
            changes.add("the original no longer has a file".to_string(), &gone.path);
        }
    }
    Ok(changes.lines())
}

/// The cases that `--case` names. Every case when it names none.
struct Asked(Vec<Regex>);

impl Asked {
    fn of(patterns: &[String]) -> Result<Self> {
        Ok(Self(
            patterns.iter().map(|p| glob(p)).collect::<Result<_>>()?,
        ))
    }

    fn has(&self, name: &str) -> bool {
        self.0.is_empty() || self.0.iter().any(|re| re.is_match(name))
    }
}

/// What no longer fits, and the cases where that happens. The same change is told once.
#[derive(Default)]
struct Changes(Vec<(String, Vec<String>)>);

impl Changes {
    fn add(&mut self, what: String, case: &str) {
        match self.0.iter_mut().find(|(known, _)| *known == what) {
            Some((_, cases)) => cases.push(case.to_string()),
            None => self.0.push((what, vec![case.to_string()])),
        }
    }

    fn everywhere(&mut self, what: String) {
        self.0.push((what, Vec::new()));
    }

    fn lines(&self) -> Vec<String> {
        const SHOWN: usize = 5;
        let line = |(what, cases): &(String, Vec<String>)| {
            let mut text = what.clone();
            let names: Vec<String> = cases.iter().take(SHOWN).map(|c| format!("`{c}`")).collect();
            if !names.is_empty() {
                let _ = write!(text, ": {}", names.join(", "));
            }
            if cases.len() > SHOWN {
                let _ = write!(text, " and {} more", cases.len() - SHOWN);
            }
            text
        };
        self.0.iter().map(line).collect()
    }
}

impl Recording {
    /// Fails if the recording was made for other cases, other inputs, another command or another
    /// version of the original. `cases` are all the ones of the contract, also when only some of them
    /// will run.
    pub(in crate::diff) fn check(&self, opts: &DiffOptions, cases: &[CaseSpec]) -> Result<()> {
        let mut changes = self.changes(opts, cases)?;
        let sources = source_changes(&self.contents.sources, opts)?;
        let same_answers = if sources.is_empty() {
            ""
        } else {
            ". Where it runs, `cargo riir status --check-old` says whether its answers changed too"
        };
        changes.extend(sources);
        self.refuse(&changes, same_answers)
    }

    /// The same, for any version of the original.
    pub(super) fn check_cases(&self, opts: &DiffOptions, cases: &[CaseSpec]) -> Result<()> {
        self.refuse(&self.changes(opts, cases)?, "")
    }

    fn refuse(&self, changes: &[String], hint: &str) -> Result<()> {
        if changes.is_empty() {
            return Ok(());
        }
        bail!(
            "the recording {0} was made for something else, so nothing was compared:\n  - {1}\nIf the \
             contract is right, record again where the original runs: `cargo riir diff --save-old {0}`{hint}",
            self.shown,
            changes.join("\n  - ")
        )
    }

    fn changes(&self, opts: &DiffOptions, cases: &[CaseSpec]) -> Result<Vec<String>> {
        let mut changes = Changes::default();
        self.check_header(opts, &mut changes);

        let mut recorded: HashMap<&str, &Case> = HashMap::new();
        for found in &self.contents.cases {
            let case = &found.case;
            if recorded.insert(&case.name, case).is_some() {
                changes.add(
                    "recorded twice, so the file is damaged".to_string(),
                    &case.name,
                );
            }
        }
        let names: HashSet<String> = cases.iter().map(|c| clean(&c.name)).collect();
        // With every recorded case still here, what is not recorded was added since, and `--case`
        // may leave it out. A recorded case that is gone may be one of them under a new name.
        let only_added = recorded.keys().all(|name| names.contains(*name));
        let asked = Asked::of(&opts.select.cases)?;
        for spec in cases {
            let now = describe(spec, opts)?;
            match recorded.get(now.name.as_str()) {
                // It is not run, and the report says that the run is a part of the contract.
                None if only_added && !asked.has(&now.name) => {}
                None => changes.add(
                    "not in the recording, so nobody knows what the original answers".to_string(),
                    &now.name,
                ),
                Some(then) => self.check_case(then, &now, spec, opts, &mut changes)?,
            }
        }
        for found in &self.contents.cases {
            if !names.contains(&found.case.name) {
                changes.add(
                    "recorded, and no longer in the contract (bring it back if nobody meant to drop it)"
                        .to_string(),
                    &found.case.name,
                );
            }
        }

        Ok(changes.lines())
    }

    fn check_header(&self, opts: &DiffOptions, changes: &mut Changes) {
        let then = &self.contents.header;
        if then.old != opts.old {
            changes.everywhere(format!(
                "`old` was `{}` and is now `{}`",
                then.old, opts.old
            ));
        }
        if then.clean_env != opts.clean_env {
            changes.everywhere(format!(
                "`clean_env` was {} and is now {}",
                then.clean_env, opts.clean_env
            ));
        }
        if then.fresh != opts.fresh {
            changes.everywhere(format!(
                "`cwd = \"fresh\"` was {} and is now {}",
                if then.fresh { "set" } else { "not set" },
                if opts.fresh { "set" } else { "not set" }
            ));
        }
        let files = compared_files(opts);
        if then.files != files {
            let list = |files: &[String]| match files {
                [] => "empty".to_string(),
                files => format!("`{}`", files.join("`, `")),
            };
            changes.everywhere(format!(
                "[diff.files] compare was {} and is now {}",
                list(&then.files),
                list(&files)
            ));
        }
    }

    fn check_case(
        &self,
        then: &Case,
        now: &Case,
        spec: &CaseSpec,
        opts: &DiffOptions,
        changes: &mut Changes,
    ) -> Result<()> {
        if then.args != now.args {
            let what = format!("the args were `{}` and are now `{}`", then.args, now.args);
            changes.add(what, &now.name);
        }
        if then.before != now.before {
            let was = then.before.as_deref().unwrap_or("none");
            let is = now.before.as_deref().unwrap_or("none");
            changes.add(format!("`before` was `{was}` and is now `{is}`"), &now.name);
        }
        if then.steps != now.steps {
            changes.add("the steps changed".to_string(), &now.name);
        }
        if then.unset != now.unset {
            let names = |list: &[String]| match list {
                [] => "none".to_string(),
                list => list.join(", "),
            };
            let (was, is) = (names(&then.unset), names(&now.unset));
            changes.add(format!("`unset` was {was} and is now {is}"), &now.name);
        }
        if then.fixture != now.fixture {
            changes.add("the fixture changed".to_string(), &now.name);
        }
        let common: BTreeMap<String, String> = opts.env.iter().cloned().collect();
        let env_then = merged(&self.contents.header.env, &then.env);
        let env_now = merged(&common, &now.env);
        let names: BTreeMap<_, _> = env_then.iter().chain(&env_now).collect();
        for name in names.into_keys() {
            let (a, b) = (env_then.get(name), env_now.get(name));
            if a != b {
                let what = format!("{name} was {} and is now {}", value(a), value(b));
                changes.add(what, &now.name);
            }
        }
        let dir = opts.dir.as_deref();
        for (what, then, now_is, path) in [
            ("input", &then.input, &now.input, &spec.input),
            ("stdin", &then.stdin, &now.stdin, &spec.stdin),
        ] {
            if let Some(change) = changed(what, then.as_ref(), now_is.as_ref(), || {
                path.as_deref().map(|path| read(dir, path)).transpose()
            })? {
                changes.add(change, &now.name);
            }
        }
        Ok(())
    }
}

/// The variables of a case: its own win.
fn merged<'a>(
    common: &'a BTreeMap<String, String>,
    own: &'a BTreeMap<String, String>,
) -> BTreeMap<&'a String, &'a String> {
    common.iter().chain(own).collect()
}

fn value(value: Option<&&String>) -> String {
    value.map_or_else(|| "not set".to_string(), |v| format!("`{v}`"))
}

/// How the file a case reads changed. `data` reads it again.
fn changed(
    what: &str,
    then: Option<&Source>,
    now: Option<&Source>,
    data: impl Fn() -> Result<Option<Vec<u8>>>,
) -> Result<Option<String>> {
    let (Some(a), Some(b)) = (then, now) else {
        let path =
            |s: Option<&Source>| s.map_or_else(|| "none".to_string(), |s| format!("`{}`", s.path));
        return Ok((then != now).then(|| {
            format!(
                "the {what} file was {} and is now {}",
                path(then),
                path(now)
            )
        }));
    };
    if a.path != b.path {
        return Ok(Some(format!(
            "the {what} file was `{}` and is now `{}`",
            a.path, b.path
        )));
    }
    if a.sha256 == b.sha256 {
        return Ok(None);
    }
    let data = data()?.unwrap_or_default();
    Ok(Some(if only_line_endings(&data, a) {
        line_endings_changed(what)
    } else {
        format!("the contents of the {what} file changed (restore it if nobody meant to)")
    }))
}

fn line_endings_changed(what: &str) -> String {
    format!(
        "only the line endings of the {what} file changed. git does that on Windows: mark those files \
         `-text` in .gitattributes and check them out again"
    )
}

/// `data` is what was recorded, but for CRLF where there was LF, or the other way around.
fn only_line_endings(data: &[u8], then: &Source) -> bool {
    same_but_line_endings(data, &then.sha256)
}

/// `data` hashes to `sha256` once its line endings are made LF or CRLF. `cargo riir ported` tells
/// that change from a real one with it.
pub(crate) fn same_but_line_endings(data: &[u8], sha256_then: &str) -> bool {
    let (lf, crlf) = line_endings(data);
    [lf, crlf].iter().any(|text| sha256(text) == sha256_then)
}

/// The same text with LF and with CRLF.
fn line_endings(data: &[u8]) -> (Vec<u8>, Vec<u8>) {
    let (mut lf, mut crlf) = (Vec::new(), Vec::new());
    for line in data.split_inclusive(|b| *b == b'\n') {
        let Some(text) = line.strip_suffix(b"\n") else {
            lf.extend_from_slice(line);
            crlf.extend_from_slice(line);
            continue;
        };
        let text = text.strip_suffix(b"\r").unwrap_or(text);
        lf.extend_from_slice(text);
        lf.push(b'\n');
        crlf.extend_from_slice(text);
        crlf.extend_from_slice(b"\r\n");
    }
    (lf, crlf)
}
