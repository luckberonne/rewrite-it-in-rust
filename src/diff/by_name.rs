//! Outputs that differ only in the name the program was called by.
//!
//! A mixed build has to be another file (`./tool` and `./tool-mixed`), and usage and getopt messages
//! start with that name. The difference is real but it is not the port's: this finds it, and the
//! report suggests the mask with the narrowest scope. `--compare-stderr` alone would fail for ever.

use super::exec::CaseRun;
use super::suggest::SuggestedReplace;
use super::{CaseResult, DiffOptions, DiffReport};
use regex::bytes::Regex;
use std::collections::BTreeSet;

/// How many words of a command can be the program: `python3 old.py {}` has two.
const WORDS: usize = 3;

/// What a command may call itself in its messages: its first words, and their last parts.
fn names(command: &str) -> Vec<String> {
    let mut names = Vec::new();
    let words = command
        .split_whitespace()
        .filter(|w| !w.starts_with('-') && !w.contains(['{', '=', '$', '\'', '"']))
        .take(WORDS);
    for word in words {
        for name in [word, word.rsplit(['/', '\\']).next().unwrap_or(word)] {
            if !name.is_empty() && !names.iter().any(|n| n == name) {
                names.push(name.to_string());
            }
        }
    }
    names
}

fn replaced(text: &[u8], name: &str) -> Vec<u8> {
    let pattern = Regex::new(&regex::escape(name)).expect("an escaped name is a pattern");
    pattern.replace_all(text, &b"\0"[..]).into_owned()
}

/// The names that, taken out of both outputs, leave them equal. `None`: they differ in more, or
/// are equal.
pub(super) fn only_the_name(
    old: &[u8],
    new: &[u8],
    names_old: &[String],
    names_new: &[String],
) -> Option<(String, String)> {
    if old == new {
        return None;
    }
    for a in names_old {
        for b in names_new {
            if a != b && replaced(old, a) == replaced(new, b) {
                return Some((a.clone(), b.clone()));
            }
        }
    }
    None
}

/// Whether everything that differs between the outputs differs only so, and in which stream. The
/// exit status must be the same: a program that fails differently is not a matter of its name.
pub(super) fn of_case(run: &CaseRun, opts: &DiffOptions) -> Option<(&'static str, String, String)> {
    if run.old.code != run.new.code || run.old.signal != run.new.signal {
        return None;
    }
    let (old, new) = (names(&opts.old), names(&opts.new));
    let streams = [
        ("stdout", &run.old.stdout, &run.new.stdout),
        ("stderr", &run.old.stderr, &run.new.stderr),
    ];
    let mut found = None;
    for (stream, a, b) in streams {
        if a != b {
            let (x, y) = only_the_name(a, b, &old, &new)?;
            found.get_or_insert((stream, x, y));
        }
    }
    found
}

/// What the cases that differ only in the name say, for the report.
#[derive(Debug, Clone, serde::Serialize)]
pub struct ByName {
    /// How many cases.
    pub cases: usize,
    /// The names old and new called themselves by, in the first case.
    pub old: String,
    pub new: String,
    /// The mask with the narrowest scope: these names, this stream, this case if it is one.
    pub suggestion: SuggestedReplace,
}

impl ByName {
    pub(super) fn of(cases: &[CaseResult]) -> Option<Self> {
        let found: Vec<&CaseResult> = cases.iter().filter(|c| c.by_name.is_some()).collect();
        let first = found.first()?;
        let named = |pick: fn(&NameOnly) -> &str| -> BTreeSet<String> {
            found
                .iter()
                .filter_map(|c| c.by_name.as_ref())
                .map(|n| pick(n).to_string())
                .collect()
        };
        let streams = named(|n| n.stream.as_str());
        let mut all: Vec<String> = named(|n| n.old.as_str())
            .into_iter()
            .chain(named(|n| n.new.as_str()))
            .collect();
        // The longer name first: `tool-mixed` before `tool`.
        all.sort_by_key(|n| std::cmp::Reverse(n.len()));
        let pattern = all
            .iter()
            .map(|n| regex::escape(n))
            .collect::<Vec<_>>()
            .join("|");
        let name = first.by_name.as_ref()?;
        Some(ByName {
            cases: found.len(),
            old: name.old.clone(),
            new: name.new.clone(),
            suggestion: SuggestedReplace {
                pattern,
                with: "<program>".to_string(),
                case: first.input.clone(),
                first: name.old.clone(),
                later: name.new.clone(),
                only_case: (found.len() == 1).then(|| first.input.clone()),
                only_output: (streams.len() == 1).then(|| name.stream.clone()),
            },
        })
    }

    /// One line for the reports.
    pub fn text(&self, total: usize) -> String {
        format!(
            "{} of {total} case(s) differ only in the name the program was called by (old `{}`, new `{}`). \
             The port is not the cause: to compare that output anyway, mask just the name:\n{}",
            self.cases,
            self.old,
            self.new,
            self.suggestion.toml().trim_end()
        )
    }
}

/// The names a case differs in, and where.
#[derive(Debug, Clone, serde::Serialize)]
pub struct NameOnly {
    pub stream: String,
    pub old: String,
    pub new: String,
}

impl NameOnly {
    pub(super) fn of(found: Option<(&'static str, String, String)>) -> Option<Self> {
        let (stream, old, new) = found?;
        Some(NameOnly {
            stream: stream.to_string(),
            old,
            new,
        })
    }
}

impl DiffReport {
    /// The line about outputs that differ only in the name of the program, if any case does.
    pub fn by_name_text(&self) -> Option<String> {
        Some(self.by_name.as_ref()?.text(self.cases.len()))
    }
}
