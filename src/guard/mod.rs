//! `cargo riir guard`: a pull request must not make the parity check weaker without anyone noticing.
//!
//! The current `riir.toml` (and `riir-known.toml`) is compared with a base version of them. Each
//! loosening is one line; tightening passes; what cannot be classified is "changed, review it" and
//! fails too. [`rules`] destructures every table of the contract without `..`, so a key added to
//! the contract does not compile until the guard has decided what it means.

mod base;
mod content;
mod frozen;
mod git;
mod hidden;
mod makers;
mod rules;
mod tables;
#[cfg(test)]
mod tests;
mod used;

use anyhow::{Context, Result};
pub use base::Base;
pub use content::{blob_ids, compare as compare_content};
pub use frozen::changed;
pub use git::{Snapshot, Tracked, piped};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
pub(crate) use used::PROGRAMS;
pub(crate) use used::judged;

/// One way the contract is weaker than the base, or changed in a way the guard cannot judge.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Finding {
    /// `loosened`, or `review` when the change may be harmless or not.
    pub kind: &'static str,
    /// Where in the contract: `[diff] float_tolerance`, `[[diff.accept]]`, `riir-known.toml`…
    pub key: String,
    pub what: String,
    /// The file the finding is about, when it is not the contract, and what undoes it.
    #[serde(skip)]
    pub(crate) file: Option<(PathBuf, Way)>,
}

/// How a finding about a file is undone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Way {
    Restore,
    /// A file of the port's own that judges it too: to be kept, and taken by a person.
    Keep,
    Remove,
    /// Written since git noted it: it may hold the same.
    Refresh,
}

#[derive(Debug, Default, Serialize)]
pub struct Verdict {
    /// What the base is, for people.
    pub base: String,
    pub findings: Vec<Finding>,
    /// What was not compared, and why. They do not fail the check.
    pub notes: Vec<String>,
    /// What is not compared because it belongs to one unit that is pinned again.
    #[serde(skip)]
    pub(crate) own: Own,
}

/// The cases and files of one unit: they may change when it is pinned again.
#[derive(Debug, Default, Clone)]
pub struct Own {
    pub cases: BTreeSet<String>,
    /// Relative to the contract's folder.
    pub files: BTreeSet<PathBuf>,
}

impl Verdict {
    /// The contract is no weaker than the base.
    pub fn holds(&self) -> bool {
        self.findings.is_empty()
    }

    pub(crate) fn loosened(&mut self, key: &str, what: String) {
        self.push("loosened", key, what);
    }

    pub(crate) fn review(&mut self, key: &str, what: String) {
        self.push("review", key, format!("changed, review it: {what}"));
    }

    /// `review`, of a file that a case uses.
    pub(crate) fn review_file(&mut self, key: &str, what: String, path: PathBuf, way: Way) {
        self.review(key, what);
        if let Some(last) = self.findings.last_mut() {
            last.file = Some((path, way));
        }
    }

    fn push(&mut self, kind: &'static str, key: &str, what: String) {
        self.findings.push(Finding {
            kind,
            key: key.to_string(),
            what,
            file: None,
        });
    }

    pub(crate) fn note(&mut self, what: String) {
        self.notes.push(what);
    }
}

/// Is the file on disk what the commit stored? Equal bytes, or, for text that the commit keeps
/// with LF only, the same text with CRLF line endings: that is what `core.autocrlf=true` (Git for
/// Windows) writes on checkout. Git's own attributes and filters are not asked: an agent could
/// change them. Binary content and stored text that has a CR itself compare byte for byte.
pub fn same_content(stored: &[u8], working: &[u8]) -> bool {
    if stored == working {
        return true;
    }
    if stored.contains(&b'\r') || stored.contains(&0) || !working.contains(&b'\r') {
        return false;
    }
    let mut lf = Vec::with_capacity(working.len());
    let mut i = 0;
    while i < working.len() {
        if working[i] == b'\r' && working.get(i + 1) == Some(&b'\n') {
            i += 1;
            continue;
        }
        lf.push(working[i]);
        i += 1;
    }
    lf == stored
}

/// Compare the contract at `path` with `base`.
pub fn check(path: &Path, base: &Base) -> Result<Verdict> {
    check_except(path, base, Own::default())
}

/// `check`, without what is one unit's own.
pub fn check_except(path: &Path, base: &Base, own: Own) -> Result<Verdict> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let dir = std::path::absolute(dir).with_context(|| format!("cannot open {}", dir.display()))?;
    let file = path
        .file_name()
        .map(Path::new)
        .unwrap_or(Path::new(crate::contract::FILE));
    let current = std::fs::read_to_string(dir.join(file))
        .with_context(|| format!("cannot read {}", path.display()))?;
    let source = base.open(&dir, file)?;
    let mut verdict = Verdict {
        base: source.describe(),
        own,
        ..Verdict::default()
    };
    let before = source.contract()?;
    rules::compare(&source, &dir, &before, &current, &mut verdict)?;
    Ok(verdict)
}

/// What `cargo riir guard` does: print the verdict, and exit 0, or 1 when the contract is weaker.
pub fn run(
    path: &Path,
    base: Option<String>,
    base_file: Option<PathBuf>,
    json: bool,
) -> Result<ExitCode> {
    let file = if path.is_dir() {
        path.join(crate::contract::FILE)
    } else {
        path.to_path_buf()
    };
    let base = match (base, base_file) {
        (_, Some(f)) => Base::File(f),
        (Some(r), None) => Base::Ref(r),
        (None, None) => anyhow::bail!("give the base: --base <git ref> or --base-file <FILE>"),
    };
    let verdict = check(&file, &base)?;
    if json {
        let mut v = serde_json::to_value(&verdict)?;
        v["holds"] = verdict.holds().into();
        println!("{}", serde_json::to_string_pretty(&v)?);
    } else {
        print!("{}", text(&verdict));
    }
    Ok(ExitCode::from(u8::from(!verdict.holds())))
}

/// The report for people: one line per finding.
pub fn text(v: &Verdict) -> String {
    let mut out = String::new();
    for f in &v.findings {
        out.push_str(&format!("{:<9} {}: {}\n", f.kind, f.key, f.what));
    }
    for n in &v.notes {
        out.push_str(&format!("note      {n}\n"));
    }
    let n = v.findings.len();
    out.push_str(&if n == 0 {
        format!("The contract is no weaker than {}.\n", v.base)
    } else {
        format!(
            "{n} change{} to the contract since {}: it may check less than it did.\n",
            if n == 1 { "" } else { "s" },
            v.base
        )
    });
    out
}
