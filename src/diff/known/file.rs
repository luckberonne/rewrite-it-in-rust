//! `riir-known.toml`: the cases that fail for now, by how they fail.
//!
//! One case per line and always in the same order, so that two branches that fix different things
//! merge, and the file reads as the list of what is left to port.

use crate::diff::groups::Failure;
use anyhow::{Context, Result};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

const HEADER: &str = "\
# Cases that fail for now. `cargo riir diff` lets each one go on failing in the same way: the programs
# end the same way, with the same kind of error, and outputs start to differ in the same manner.
# The outputs themselves are not kept, so a new bug that looks like the old one passes too.
# `cargo riir diff --update-known` takes out the ones that no longer do.
# A difference to keep goes in riir.toml instead, under [[diff.accept]], with its reason.
";

const INTERMITTENT: &str = "
# Cases that fail only at times, or never twice alike. Nothing watches them: no failure of theirs
# fails the run, and only you can take them out.
[intermittent]
";

/// How a case is on the list.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Entry {
    /// It fails in the way with this id.
    Fails(String),
    Intermittent,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct KnownList {
    ways: BTreeMap<String, Way>,
    intermittent: BTreeSet<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Way {
    how: String,
    cases: BTreeSet<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    #[serde(default)]
    failure: Vec<FailureSection>,
    #[serde(default)]
    intermittent: IntermittentSection,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct FailureSection {
    id: String,
    /// For people: the id is what counts.
    #[serde(default)]
    how: String,
    cases: Vec<String>,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct IntermittentSection {
    cases: Vec<String>,
}

impl KnownList {
    /// `None` when there is no such file.
    pub(crate) fn read(path: &Path) -> Result<Option<Self>> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text)
                .with_context(|| format!("in {}", path.display()))
                .map(Some),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
        }
    }

    pub(crate) fn parse(text: &str) -> Result<Self> {
        let file: File = toml::from_str(text)?;
        let mut list = KnownList {
            intermittent: file.intermittent.cases.into_iter().collect(),
            ..KnownList::default()
        };
        // A merge can leave the same way twice.
        for section in file.failure {
            let way = list.ways.entry(section.id).or_default();
            way.how = section.how;
            way.cases.extend(section.cases);
        }
        Ok(list)
    }

    pub(crate) fn render(&self) -> String {
        let mut out = HEADER.to_string();
        let ways = self.ways.iter().filter(|(_, way)| !way.cases.is_empty());
        for (id, way) in ways {
            let _ = write!(
                out,
                "\n[[failure]]\nid = {}\nhow = {}\n",
                quoted(id),
                quoted(&way.how)
            );
            write_cases(&mut out, &way.cases);
        }
        if !self.intermittent.is_empty() {
            out.push_str(INTERMITTENT);
            write_cases(&mut out, &self.intermittent);
        }
        out
    }

    /// Every case with how it is listed. After a bad merge, one can be here twice.
    pub(super) fn entries(&self) -> Vec<(String, Entry)> {
        let failing = self.ways.iter().flat_map(|(id, way)| {
            way.cases
                .iter()
                .map(|case| (case.clone(), Entry::Fails(id.clone())))
        });
        let intermittent = self
            .intermittent
            .iter()
            .map(|case| (case.clone(), Entry::Intermittent));
        failing.chain(intermittent).collect()
    }

    /// Every listed case with how it is listed ("fails <id>" or "intermittent"), for what compares
    /// two versions of the list.
    pub(crate) fn listed(&self) -> Vec<(String, String)> {
        let how = |entry| match entry {
            Entry::Fails(id) => format!("fails {id}"),
            Entry::Intermittent => "intermittent".to_string(),
        };
        let all = self.entries().into_iter();
        all.map(|(case, entry)| (case, how(entry))).collect()
    }

    pub(crate) fn len(&self) -> usize {
        self.ways.values().map(|w| w.cases.len()).sum::<usize>() + self.intermittent.len()
    }

    /// What the list says about a way of failing, for people.
    pub(super) fn how(&self, id: &str) -> &str {
        self.ways.get(id).map_or("", |way| &way.how)
    }

    pub(super) fn has(&self, case: &str, entry: &Entry) -> bool {
        match entry {
            Entry::Fails(id) => self.ways.get(id).is_some_and(|w| w.cases.contains(case)),
            Entry::Intermittent => self.intermittent.contains(case),
        }
    }

    pub(super) fn add_failing(&mut self, case: &str, failure: &Failure) {
        let way = self.ways.entry(failure.id.clone()).or_default();
        way.how.clone_from(&failure.how);
        way.cases.insert(case.to_string());
    }

    pub(super) fn add_intermittent(&mut self, case: &str) {
        self.intermittent.insert(case.to_string());
    }

    pub(super) fn remove(&mut self, case: &str, entry: &Entry) {
        match entry {
            Entry::Intermittent => {
                self.intermittent.remove(case);
            }
            Entry::Fails(id) => {
                if let Some(way) = self.ways.get_mut(id) {
                    way.cases.remove(case);
                    if way.cases.is_empty() {
                        self.ways.remove(id);
                    }
                }
            }
        }
    }

    /// Take a case out, however it is listed.
    pub(super) fn forget(&mut self, case: &str) {
        self.intermittent.remove(case);
        self.ways.retain(|_, way| {
            way.cases.remove(case);
            !way.cases.is_empty()
        });
    }
}

fn write_cases(out: &mut String, cases: &BTreeSet<String>) {
    out.push_str("cases = [\n");
    for case in cases {
        let _ = writeln!(out, "    {},", quoted(case));
    }
    out.push_str("]\n");
}

/// A TOML string on one line, whatever is in it.
fn quoted(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' | '\\' => {
                out.push('\\');
                out.push(c);
            }
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04X}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_reads_back() {
        let mut list = KnownList::default();
        let number = Failure::new("stdout: a number");
        let odd = Failure::new("old: exit 0, new: exit 101 (panic in a.rs: called `f(\"x\")`)");
        list.add_failing("in/b.txt", &number);
        list.add_failing("in/a.txt", &number);
        list.add_failing("a \"quoted\" \\ name\nwith\ttwo lines, \u{7f} and ñ", &odd);
        list.add_intermittent("race");
        assert_eq!(KnownList::parse(&list.render()).unwrap(), list);
        assert_eq!(list.len(), 4);
        let text = list.render();
        assert!(
            text.contains("cases = [\n    \"in/a.txt\",\n    \"in/b.txt\",\n]"),
            "{text}"
        );

        list.remove("in/a.txt", &Entry::Fails(number.id.clone()));
        list.forget("in/b.txt");
        list.forget("race");
        assert_eq!(list.len(), 1);
        assert_eq!(KnownList::parse(&list.render()).unwrap(), list);
        assert!(!list.render().contains("intermittent"), "{}", list.render());
    }

    #[test]
    fn a_merge_can_repeat_a_way_and_a_typo_is_an_error() {
        let way = |case: &str| format!("[[failure]]\nid = 'ab'\nhow = 'x'\ncases = ['{case}']\n");
        let list = KnownList::parse(&(way("a") + &way("b"))).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(KnownList::parse("").unwrap(), KnownList::default());
        assert!(KnownList::parse("[[failures]]\nid = 'a'\ncases = []").is_err());
        assert!(KnownList::parse("[[failure]]\nid = 'a'\ncase = ['b']").is_err());
    }
}
