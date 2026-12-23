//! What the report has to say about `[[diff.compare]]`: entries and paths that do nothing, outputs
//! that are not what they should be, and keys that are there twice.

use super::json::{Item, Kind, Reading};
use super::{CompareAs, Format, JsonPath, path};
use crate::diff::DiffOptions;
use crate::diff::compare::masked;
use crate::diff::mask::Side;
use serde::Serialize;
use std::collections::HashSet;

/// Set when the contract has `[[diff.compare]]` entries.
#[derive(Debug, Clone, Default, Serialize)]
pub struct CompareNotes {
    /// Entries that covered no output, and paths that led nowhere.
    pub unused: Vec<String>,
    /// Outputs that are not JSON, or not only, and why. That part was compared as text.
    pub not_json: Vec<String>,
    /// The first repeated key of each output that has any. Parsers disagree about them.
    pub repeated_keys: Vec<String>,
}

impl CompareNotes {
    /// One line each.
    pub fn texts(&self) -> Vec<String> {
        let some_of = |list: &[String]| {
            const SHOWN: usize = 3;
            let shown = list[..list.len().min(SHOWN)].join("; ");
            match list.len().saturating_sub(SHOWN) {
                0 => shown,
                more => format!("{shown}; and {more} more"),
            }
        };
        let mut texts: Vec<String> = self
            .unused
            .iter()
            .map(|u| format!("[[diff.compare]] {u}: a typo, or an entry to remove"))
            .collect();
        if !self.not_json.is_empty() {
            texts.push(format!(
                "{} output(s) read as JSON have something else in them, which was compared as text: {}",
                self.not_json.len(),
                some_of(&self.not_json)
            ));
        }
        if !self.repeated_keys.is_empty() {
            texts.push(format!(
                "{} output(s) repeat a key, and each parser keeps the one it likes: {}",
                self.repeated_keys.len(),
                some_of(&self.repeated_keys)
            ));
        }
        texts
    }
}

/// Collects them from every output that gets compared.
pub(in crate::diff) struct Notes<'a> {
    opts: &'a DiffOptions,
    /// By entry: whether it covered an output with something in it, and which of its paths led
    /// somewhere, `ignore` first.
    used: Vec<(bool, Vec<bool>)>,
    printed: bool,
    notes: CompareNotes,
}

impl<'a> Notes<'a> {
    pub(in crate::diff) fn new(opts: &'a DiffOptions) -> Self {
        let used = opts
            .compare
            .iter()
            .map(|c| (false, vec![false; c.ignore.len() + c.unordered.len()]))
            .collect();
        Notes {
            opts,
            used,
            printed: false,
            notes: CompareNotes::default(),
        }
    }

    /// Nothing to collect.
    pub(in crate::diff) fn idle(&self) -> bool {
        self.used.is_empty()
    }

    /// Look at one output of one program, `who`. `case` is what the reports call it, and `covered_as`
    /// the name that entries go by (see [`DiffOptions::for_case`]).
    pub(in crate::diff) fn saw(
        &mut self,
        (case, covered_as): (&str, &str),
        output: &str,
        who: &str,
        bytes: &[u8],
    ) {
        if bytes.trim_ascii().is_empty() {
            return;
        }
        self.printed = true;
        let covers = |c: &CompareAs| c.covers_case(covered_as) && c.covers(output);
        let Some(i) = self.opts.compare.iter().rposition(covers) else {
            return;
        };
        let entry = &self.opts.compare[i];
        let (used, led) = &mut self.used[i];
        *used = true;
        if entry.format != Format::Json {
            return;
        }
        let side = if who == "old" { Side::Old } else { Side::New };
        let reading = Reading::of(masked(bytes, output, side, &self.opts.for_case(covered_as)));
        let place = format!("{case} ({output} of {who}");
        if let Some(why) = reading.why() {
            self.notes.not_json.push(format!("{place}, {why})"));
        }
        if led.contains(&false) {
            let paths: Vec<&JsonPath> = entry.ignore.iter().chain(&entry.unordered).collect();
            for item in &reading.items {
                if let Item::Json(root) = item {
                    path::find(&reading, *root, &paths, |node, path| {
                        led[path] |=
                            path < entry.ignore.len() || reading.node(node).kind == Kind::List;
                        true
                    });
                }
            }
        }
        if let Some(node) = repeated_key(&reading) {
            let path = path::show(&reading, node);
            self.notes
                .repeated_keys
                .push(format!("`{path}` in {place})"));
        }
    }

    pub(in crate::diff) fn finish(self, partial: bool) -> Option<CompareNotes> {
        if self.used.is_empty() {
            return None;
        }
        let mut notes = self.notes;
        // The cases that did not run, or an output that nobody printed, may be the ones it is for.
        if partial || !self.printed {
            return Some(notes);
        }
        for (entry, (used, led)) in self.opts.compare.iter().zip(&self.used) {
            let scope = entry.scope();
            if !used {
                notes.unused.push(format!(
                    "as = {}{scope} covers no output",
                    entry.format.name()
                ));
                continue;
            }
            let names = std::iter::repeat_n("ignore", entry.ignore.len())
                .chain(std::iter::repeat("unordered"));
            let paths = entry.ignore.iter().chain(&entry.unordered);
            for ((path, name), led) in paths.zip(names).zip(led) {
                if !led {
                    let what = if name == "ignore" {
                        "nothing"
                    } else {
                        "no list"
                    };
                    let path = path.as_str();
                    notes
                        .unused
                        .push(format!("{name} `{path}`{scope} matched {what}"));
                }
            }
        }
        Some(notes)
    }
}

/// The second of two members with the same key.
fn repeated_key(reading: &Reading) -> Option<u32> {
    let objects = reading
        .all()
        .filter(|i| reading.node(*i).kind == Kind::Object);
    for object in objects {
        let mut seen = HashSet::new();
        let mut members = reading.children(object);
        let again = members.find(|c| !seen.insert(reading.key(*c)));
        if again.is_some() {
            return again;
        }
    }
    None
}
