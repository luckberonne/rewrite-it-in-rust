//! What a report adds to its verdict: what was left out of the comparison, and what to do about it.
//! The terminal, Markdown and JUnit reports print the same words.

use super::{CompareNotes, DiffReport};

impl DiffReport {
    /// stderr differs, and nobody compares it.
    pub fn stderr_text(&self) -> Option<String> {
        let (case, d) = self
            .cases
            .iter()
            .find_map(|c| Some((&c.input, c.stderr_diff.as_ref()?)))?;
        let differs = format!(
            "stderr differs in {} of {} case(s)",
            self.stderr_differs,
            self.cases.len()
        );
        if self.stderr_ignored {
            return Some(format!("{differs}, ignored by the contract"));
        }
        let quote = |line: &str| match line {
            "" => "an empty line".to_string(),
            line => format!("`{line}`"),
        };
        Some(format!(
            "{differs} and is not compared. First, {case} {}: old {}, new {}. If it is part of \
             the contract, compare it with --compare-stderr or stderr = \"strict\"; if not, say so \
             with stderr = \"ignore\"",
            d.at(),
            quote(&d.old),
            quote(&d.new)
        ))
    }

    /// What there is to say about the `[[diff.compare]]` entries.
    pub fn compare_texts(&self) -> Vec<String> {
        let notes = self.compare_notes.as_ref();
        notes.map(CompareNotes::texts).unwrap_or_default()
    }

    /// What "every input" leaves out of the claim.
    pub(super) fn aside(&self) -> &'static str {
        if self.stderr_differs > 0 && !self.stderr_ignored {
            ", stderr aside"
        } else {
            ""
        }
    }

    /// Entries for `riir.toml` that would mask what changed between runs, as TOML.
    pub fn suggested_toml(&self) -> Option<String> {
        if self.suggested_replace.is_empty() {
            return None;
        }
        let entries: Vec<String> = self
            .suggested_replace
            .iter()
            .map(|s| {
                format!(
                    "# {}: `{}` on one run, `{}` on another\n{}",
                    s.case.replace(char::is_control, " "),
                    s.first,
                    s.later,
                    s.toml()
                )
            })
            .collect();
        Some(entries.join("\n"))
    }
}

/// Introduces [`DiffReport::suggested_toml`].
pub(super) const SUGGESTED: &str = "What changes between runs looks like a timestamp, a duration, an id or a \
temporary path. If it is not part of the contract, this masks it in riir.toml:";
