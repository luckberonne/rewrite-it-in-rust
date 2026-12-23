//! The `[[diff.replace]]` entries: what each one covers, and masks that keep identity.
//!
//! A plain mask turns every match into the same text. A numbered one turns each distinct match into
//! its own: `<id-1>`, `<id-2>`, in the order they first appear in the outputs of a case. Two outputs
//! agree only if they repeat and cross the same ids in the same way.

use super::scope::Scope;
use super::DiffOptions;
use regex::bytes::Regex;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, PoisonError};

/// Which of the two outputs under comparison a text is. For the runs of one program, the first and
/// the later one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Side {
    Old,
    New,
}

/// One `[[diff.replace]]` entry.
#[derive(Debug, Clone)]
pub struct Mask {
    pub pattern: Regex,
    pub with: String,
    /// Each distinct match gets its own number instead of the same `with`.
    pub numbered: bool,
    scope: Scope,
}

impl Mask {
    pub fn new(pattern: Regex, with: String) -> Self {
        Mask {
            pattern,
            with,
            numbered: false,
            scope: Scope::default(),
        }
    }

    pub fn numbered(mut self) -> Self {
        self.numbered = true;
        self
    }

    pub fn within(mut self, scope: Scope) -> Self {
        self.scope = scope;
        self
    }

    pub(crate) fn covers_case(&self, name: &str) -> bool {
        self.scope.covers_case(name)
    }

    pub(crate) fn covers(&self, output: &str) -> bool {
        self.scope.covers(output)
    }

    /// Where it applies, for the reports: ` in tests/api, stdout`. Empty without limits.
    pub(crate) fn scope(&self) -> String {
        self.scope.label()
    }

    /// The text after this mask, with the number of each match taken from `numbers`.
    fn apply(&self, bytes: &[u8], at: Option<(&Numbers, Side, usize)>) -> Vec<u8> {
        let with = self.with.as_bytes();
        let done = match at.filter(|_| self.numbered) {
            Some((numbers, side, index)) => {
                self.pattern
                    .replace_all(bytes, |found: &regex::bytes::Captures<'_>| {
                        self.name(numbers.number(side, index, &found[0]))
                            .into_bytes()
                    })
            }
            None if self.numbered => self.pattern.replace_all(bytes, self.name(0).as_bytes()),
            None => self.pattern.replace_all(bytes, with),
        };
        done.into_owned()
    }

    /// `<id>` becomes `<id-3>`, and `ID` becomes `ID-3`.
    fn name(&self, n: usize) -> String {
        match self.with.strip_suffix('>') {
            Some(open) if self.with.starts_with('<') => format!("{open}-{n}>"),
            _ => format!("{}-{n}", self.with),
        }
    }

    /// The text after this mask when nobody counts: for what only needs to know whether it matched.
    pub(crate) fn blind(&self, bytes: &[u8]) -> Vec<u8> {
        self.apply(bytes, None)
    }
}

impl From<(Regex, String)> for Mask {
    fn from((pattern, with): (Regex, String)) -> Self {
        Mask::new(pattern, with)
    }
}

/// What a case's outputs repeat, for the numbered masks: each distinct match and its number. One table
/// for each side; the same one for every output of a case.
#[derive(Debug, Default)]
pub(crate) struct Numbers {
    sides: Mutex<[Table; 2]>,
}

#[derive(Debug, Default, Clone)]
struct Table {
    /// By mask and text.
    numbers: HashMap<(usize, Vec<u8>), usize>,
    /// How many texts each mask has numbered.
    counts: HashMap<usize, usize>,
}

impl Numbers {
    /// The number of a match: the next free one when it has not been seen.
    fn number(&self, side: Side, mask: usize, text: &[u8]) -> usize {
        let mut sides = self.sides.lock().unwrap_or_else(PoisonError::into_inner);
        let table = &mut sides[usize::from(side == Side::New)];
        if let Some(n) = table.numbers.get(&(mask, text.to_vec())) {
            return *n;
        }
        let count = table.counts.entry(mask).or_insert(0);
        *count += 1;
        let n = *count;
        table.numbers.insert((mask, text.to_vec()), n);
        n
    }

    /// The same numbers, to go on separately from here.
    fn fork(&self) -> Numbers {
        let sides = self.sides.lock().unwrap_or_else(PoisonError::into_inner);
        Numbers {
            sides: Mutex::new(sides.clone()),
        }
    }
}

/// An output after the masks that cover it, in the order of the contract.
pub(crate) fn apply_all(bytes: Vec<u8>, stream: &str, side: Side, opts: &DiffOptions) -> Vec<u8> {
    let mut masks = opts
        .replace
        .iter()
        .enumerate()
        .filter(|(_, m)| m.covers(stream))
        .peekable();
    if masks.peek().is_none() {
        return bytes;
    }
    // Without the numbers of a case, an output is numbered on its own.
    let own;
    let numbers = match &opts.numbers {
        Some(numbers) => numbers,
        None => {
            own = Arc::new(Numbers::default());
            &own
        }
    };
    let mut bytes = bytes;
    for (index, mask) in masks {
        bytes = mask.apply(&bytes, Some((numbers, side, index)));
    }
    bytes
}

impl DiffOptions {
    /// The options for one case that ran: its numbered masks count what the outputs of each side
    /// repeat, starting from stdout, and from stderr when that is compared. `streams` are the
    /// (old, new) pairs, in that order. Files get their numbers as they are compared.
    pub(crate) fn numbered(&self, streams: &[(&[u8], &[u8])]) -> std::borrow::Cow<'_, DiffOptions> {
        if !self.replace.iter().any(|m| m.numbered) {
            return std::borrow::Cow::Borrowed(self);
        }
        let mut own = self.clone();
        own.numbers = Some(Arc::new(Numbers::default()));
        for (name, (old, new)) in ["stdout", "stderr"].into_iter().zip(streams) {
            apply_all(old.to_vec(), name, Side::Old, &own);
            apply_all(new.to_vec(), name, Side::New, &own);
        }
        std::borrow::Cow::Owned(own)
    }

    /// The same numbers, for a try that must not change them.
    pub(crate) fn forked(&self) -> std::borrow::Cow<'_, DiffOptions> {
        let Some(numbers) = &self.numbers else {
            return std::borrow::Cow::Borrowed(self);
        };
        let mut own = self.clone();
        own.numbers = Some(Arc::new(numbers.fork()));
        std::borrow::Cow::Owned(own)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opts(masks: Vec<Mask>) -> DiffOptions {
        DiffOptions {
            replace: masks,
            ..DiffOptions::default()
        }
    }

    fn id() -> Mask {
        Mask::new(Regex::new(r"id-\d+").unwrap(), "<id>".into()).numbered()
    }

    fn run(text: &str, stream: &str, opts: &DiffOptions) -> String {
        let bytes = apply_all(text.as_bytes().to_vec(), stream, Side::Old, opts);
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn numbers_by_first_appearance() {
        let opts = opts(vec![id()]);
        assert_eq!(
            run("id-7 id-9 id-7", "stdout", &opts),
            "<id-1> <id-2> <id-1>"
        );
    }

    #[test]
    fn a_case_shares_its_numbers_between_outputs() {
        let all = opts(vec![id()]);
        let streams: [(&[u8], &[u8]); 2] = [(b"id-5 id-6", b"id-1 id-2"), (b"id-6", b"id-2")];
        let own = all.numbered(&streams);
        assert_eq!(run("id-6", "stderr", &own), "<id-2>");
        assert_eq!(run("id-5", "stdout", &own), "<id-1>");
        // Another side counts on its own.
        let new = apply_all(b"id-2 id-1".to_vec(), "stdout", Side::New, &own);
        assert_eq!(new, b"<id-2> <id-1>");
    }

    #[test]
    fn only_covered_outputs_are_masked() {
        let scope = Scope::new(None, Some("stderr")).unwrap();
        let opts = opts(vec![id().within(scope)]);
        assert_eq!(run("id-7", "stdout", &opts), "id-7");
        assert_eq!(run("id-7", "stderr", &opts), "<id-1>");
    }

    #[test]
    fn names_the_numbers_after_with() {
        let plain = Mask::new(Regex::new("x").unwrap(), "ID".into()).numbered();
        assert_eq!(plain.name(2), "ID-2");
        assert_eq!(id().name(2), "<id-2>");
    }
}
