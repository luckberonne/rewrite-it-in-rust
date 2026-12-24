//! `replace` patterns that match nothing.

use super::DiffOptions;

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

    /// Look at an output that gets compared, whether its case matches or not. `case` is the name
    /// that entries go by, and `output` is `stdout`, `stderr` or `file <path>`.
    pub(super) fn saw(&mut self, (case, output): (&str, &str), bytes: &[u8]) {
        self.printed |= !bytes.is_empty();
        let Some(&last) = self.pending.last() else {
            return;
        };
        // Each pattern reads what the ones before it leave.
        let mut bytes = super::compare::line_endings(bytes, self.opts);
        let covering = self.opts.replace.iter().enumerate().take(last + 1);
        for (i, mask) in covering.filter(|(_, m)| m.covers_case(case) && m.covers(output)) {
            if mask.pattern.is_match(&bytes) {
                self.pending.retain(|p| *p != i);
                bytes = mask.blind(&bytes);
            }
        }
    }

    /// What is left, as the entries are written: the pattern, and where it was meant to apply.
    pub(super) fn finish(self) -> Vec<String> {
        if !self.printed {
            return Vec::new();
        }
        self.pending
            .iter()
            .map(|i| {
                let mask = &self.opts.replace[*i];
                format!("{}{}", mask.pattern, mask.scope())
            })
            .collect()
    }
}

/// What to say about them.
pub fn unused_text(patterns: &[String]) -> Option<String> {
    let list: Vec<String> = patterns.iter().map(|p| format!("`{p}`")).collect();
    (!list.is_empty()).then(|| {
        // ` in fuzz:…` is how an entry limited to such a `case` is written.
        let why = if patterns.iter().any(|p| p.contains(" in fuzz:")) {
            " (a generated input goes by the name of the case it was made from, not `fuzz:…`: to cover it, name that case or leave `case` out)"
        } else {
            ""
        };
        format!(
            "replace {} matched nothing in any output: a typo, or an entry to remove{why}",
            list.join(", ")
        )
    })
}
