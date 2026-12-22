//! Whether a recording still stands for the original, under the contract as it is now.
//!
//! What changes the answer of the original has to be the same: the command, and the arguments, the
//! environment and the files of each case. And the cases have to be the same ones: a missing one was
//! never compared, and an extra one is no longer compared. Nothing is run when something doesn't fit.
//! The rules of the comparison (`replace`, `stderr`, tolerances, `ignore`) can change freely.

use super::Recording;
use super::format::{Case, Source};
use crate::diff::cases::clean;
use crate::diff::exec::at;
use crate::diff::{CaseSpec, DiffOptions};
use crate::sha256::sha256;
use anyhow::{Context, Result, bail};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

/// A case as a recording describes it, before it runs.
pub(super) fn describe(case: &CaseSpec, dir: Option<&Path>) -> Result<Case> {
    let source = |path: &Path| -> Result<Source> {
        Ok(Source {
            path: clean(&path.display().to_string()),
            sha256: sha256(&read(dir, path)?),
        })
    };
    Ok(Case {
        name: clean(&case.name),
        args: case.args.clone(),
        input: case.input.as_deref().map(source).transpose()?,
        stdin: case.stdin.as_deref().map(source).transpose()?,
        env: case.env.iter().cloned().collect(),
        exit: None,
        signal: None,
    })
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

    fn text(&self) -> String {
        const SHOWN: usize = 5;
        let mut text = String::new();
        for (what, cases) in &self.0 {
            let _ = write!(text, "\n  - {what}");
            let names: Vec<String> = cases.iter().take(SHOWN).map(|c| format!("`{c}`")).collect();
            if !names.is_empty() {
                let _ = write!(text, ": {}", names.join(", "));
            }
            if cases.len() > SHOWN {
                let _ = write!(text, " and {} more", cases.len() - SHOWN);
            }
        }
        text
    }
}

impl Recording {
    /// Fails if the recording was made for other cases, other inputs or another command. `cases` are
    /// all the ones of the contract, also when only some of them will run.
    pub(in crate::diff) fn check(&self, opts: &DiffOptions, cases: &[CaseSpec]) -> Result<()> {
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
        for spec in cases {
            let now = describe(spec, opts.dir.as_deref())?;
            match recorded.get(now.name.as_str()) {
                None => changes.add(
                    "not in the recording, so nobody knows what the original answers".to_string(),
                    &now.name,
                ),
                Some(then) => self.check_case(then, &now, spec, opts, &mut changes)?,
            }
        }
        let names: HashSet<String> = cases.iter().map(|c| clean(&c.name)).collect();
        for found in &self.contents.cases {
            if !names.contains(&found.case.name) {
                changes.add(
                    "recorded, and no longer in the contract (bring it back if nobody meant to drop it)"
                        .to_string(),
                    &found.case.name,
                );
            }
        }

        if changes.0.is_empty() {
            return Ok(());
        }
        bail!(
            "the recording {0} was made for something else, so nothing was compared:{1}\nIf the \
             contract is right, record again where the original runs: `cargo riir diff --save-old {0}`",
            self.shown,
            changes.text()
        )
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
    let (lf, crlf) = line_endings(&data);
    Ok(Some(if [lf, crlf].iter().any(|d| sha256(d) == a.sha256) {
        format!(
            "only the line endings of the {what} file changed. git does that on Windows: mark those files \
             `-text` in .gitattributes and check them out again"
        )
    } else {
        format!("the contents of the {what} file changed (restore it if nobody meant to)")
    }))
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
