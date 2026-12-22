//! `replace` patterns that match nothing.

use super::DiffOptions;
use regex::bytes::Regex;

/// The patterns that have not matched any output yet.
pub(super) struct Unused<'a> {
    opts: &'a DiffOptions,
    /// By position in `opts.replace`.
    pending: Vec<usize>,
    /// Some output had something in it, so a pattern had its chance.
    printed: bool,
}

impl<'a> Unused<'a> {
    pub(super) fn new(opts: &'a DiffOptions) -> Self {
        Unused {
            opts,
            pending: (0..opts.replace.len()).collect(),
            printed: false,
        }
    }

    /// Some pattern has not matched yet.
    pub(super) fn any_left(&self) -> bool {
        !self.pending.is_empty()
    }

    /// Look at an output that gets compared, whether its case matches or not.
    pub(super) fn saw(&mut self, output: &[u8]) {
        self.printed |= !output.is_empty();
        let Some(&last) = self.pending.last() else {
            return;
        };
        // Each pattern reads what the ones before it leave.
        let mut bytes = super::compare::line_endings(output, self.opts);
        for (i, (pattern, with)) in self.opts.replace.iter().enumerate().take(last + 1) {
            if pattern.is_match(&bytes) {
                self.pending.retain(|p| *p != i);
                bytes = pattern.replace_all(&bytes, with.as_bytes()).into_owned();
            }
        }
    }

    pub(super) fn finish(self) -> Vec<String> {
        if !self.printed {
            return Vec::new();
        }
        let pattern = |i: usize| -> &Regex { &self.opts.replace[i].0 };
        self.pending
            .iter()
            .map(|i| pattern(*i).to_string())
            .collect()
    }
}

/// What to say about them.
pub fn unused_text(patterns: &[String]) -> Option<String> {
    let list: Vec<String> = patterns.iter().map(|p| format!("`{p}`")).collect();
    (!list.is_empty()).then(|| {
        format!(
            "replace {} matched nothing in any output: a typo, or an entry to remove",
            list.join(", ")
        )
    })
}
