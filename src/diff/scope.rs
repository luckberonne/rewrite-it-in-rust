//! Where a rule of the contract applies: some cases, some outputs. Shared by `[[diff.compare]]` and
//! `[[diff.replace]]`, so that `case` and `output` mean the same in both.

use super::cases::clean;
use super::select::glob;
use anyhow::{Result, bail};
use regex::Regex;

/// Names, or patterns where `*` is any text and `?` one character. A directory covers what is in it.
#[derive(Debug, Clone)]
struct Pattern {
    text: String,
    matchers: [Regex; 2],
}

impl Pattern {
    fn new(text: &str) -> Result<Self> {
        let inside = format!("{}/*", text.trim_end_matches('/'));
        Ok(Pattern {
            text: text.to_string(),
            matchers: [glob(text)?, glob(&inside)?],
        })
    }

    fn covers(&self, name: &str) -> bool {
        let name = clean(name);
        self.matchers.iter().any(|m| m.is_match(&name))
    }
}

/// The cases and outputs that a rule covers. Without limits: all of them.
#[derive(Debug, Clone, Default)]
pub struct Scope {
    case: Option<Pattern>,
    /// `stdout`, `stderr` or a file, as the reports show it.
    output: Option<Pattern>,
}

impl Scope {
    pub fn new(case: Option<&str>, output: Option<&str>) -> Result<Self> {
        for (key, text) in [("case", case), ("output", output)] {
            if text.is_some_and(|t| t.trim().is_empty()) {
                bail!("`{key}` is empty: leave it out to cover them all");
            }
        }
        Ok(Scope {
            case: case.map(Pattern::new).transpose()?,
            output: output.map(Pattern::new).transpose()?,
        })
    }

    pub(crate) fn covers_case(&self, name: &str) -> bool {
        self.case.as_ref().is_none_or(|p| p.covers(name))
    }

    pub(crate) fn covers(&self, output: &str) -> bool {
        let Some(pattern) = &self.output else {
            return true;
        };
        match output.strip_prefix("file ") {
            Some(path) => pattern.covers(path),
            None => pattern.text == output,
        }
    }

    /// Where it applies, for the reports: ` in tests/api, stdout`. Empty without limits.
    pub(crate) fn label(&self) -> String {
        let limits: Vec<&str> = [&self.case, &self.output]
            .into_iter()
            .flatten()
            .map(|p| p.text.as_str())
            .collect();
        match limits.is_empty() {
            true => String::new(),
            false => format!(" in {}", limits.join(", ")),
        }
    }
}
