//! Matches with nothing behind them but an exit code.
//!
//! Two programs that reject the same input without printing anything do agree. So do a mistyped
//! flag and a port that is still `todo!()`, so these matches are counted apart.

use super::compare::{leaves_nothing, show_line};
use super::exec::RunOutput;
use super::{CaseResult, DiffOptions};
use serde::Serialize;
use std::collections::HashMap;

/// The matches of a run that compare only the exit code.
#[derive(Debug, Clone, Default, Serialize)]
pub struct ExitCodeOnly {
    pub matches: usize,
    /// Of those, the ones where both programs fail.
    pub both_fail: usize,
    /// One of them: the most common one, by what the programs say on stderr.
    pub example: Option<QuietMatch>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct QuietMatch {
    pub input: String,
    pub exit: i32,
    /// The last line of each stderr, which is not compared.
    pub old_stderr: Option<String>,
    pub new_stderr: Option<String>,
}

impl ExitCodeOnly {
    /// `found` holds what [`look`] saw in each case.
    pub(super) fn count(cases: &[CaseResult], found: &[Option<QuietMatch>]) -> Self {
        let quiet: Vec<&QuietMatch> = cases
            .iter()
            .zip(found)
            .filter(|(c, _)| c.only_exit_code)
            .filter_map(|(_, q)| q.as_ref())
            .collect();
        let both_fail = quiet.iter().filter(|q| q.exit != 0).count();
        let mut seen: HashMap<_, usize> = HashMap::new();
        for q in &quiet {
            *seen.entry(q.what()).or_default() += 1;
        }
        // In reverse, because `max_by_key` takes the last of the most common ones.
        let example = quiet.iter().rev().max_by_key(|q| seen.get(&q.what()));
        ExitCodeOnly {
            matches: quiet.len(),
            both_fail,
            example: example.map(|q| (*q).clone()),
        }
    }

    /// More than half of the matches: whatever they prove, it is not that the outputs are the same.
    pub fn mostly(&self, matched: usize) -> bool {
        self.matches * 2 > matched
    }

    /// `39 of 40 matches compare only the exit code: …`. `None` when they all compare an output.
    pub fn text(&self, matched: usize) -> Option<String> {
        (self.matches > 0).then(|| {
            format!(
                "{} of {matched} matches compare only the exit code: {}",
                self.matches,
                reason(self.matches, self.both_fail, "fail")
            )
        })
    }

    /// `in/2: exit 2, old: …, new: …`, when a program says something on stderr.
    pub fn example_text(&self) -> Option<String> {
        let q = self.example.as_ref()?;
        if q.old_stderr.is_none() && q.new_stderr.is_none() {
            return None;
        }
        Some(format!(
            "stderr is not compared, e.g. {}: exit {}, old: {}, new: {}",
            q.input,
            q.exit,
            q.old_stderr.as_deref().unwrap_or("(nothing)"),
            q.new_stderr.as_deref().unwrap_or("(nothing)")
        ))
    }
}

impl QuietMatch {
    fn what(&self) -> (i32, Option<&str>, Option<&str>) {
        (
            self.exit,
            self.old_stderr.as_deref(),
            self.new_stderr.as_deref(),
        )
    }
}

/// Why nothing was compared in `matches` cases, `both_fail` of them with an error.
pub(super) fn reason(matches: usize, both_fail: usize, fail: &str) -> String {
    match both_fail {
        0 => "both programs succeed without output".to_string(),
        n if n == matches => format!("both programs {fail} without output"),
        n => format!("neither program prints anything (both fail in {n})"),
    }
}

/// What there is to say about a case that matches, when nothing was printed to compare.
pub(super) fn look(
    input: &str,
    old: &RunOutput,
    new: &RunOutput,
    opts: &DiffOptions,
) -> Option<QuietMatch> {
    let quiet = leaves_nothing(old, opts) && leaves_nothing(new, opts);
    Some(QuietMatch {
        input: input.to_string(),
        exit: old.code.filter(|_| quiet)?,
        old_stderr: last_error(old),
        new_stderr: last_error(new),
    })
}

/// The last line of stderr: a traceback ends with the error. A panic ends with a note about
/// backtraces, and the line before it says what happened.
pub(super) fn last_error(r: &RunOutput) -> Option<String> {
    let stderr = r.printed_err();
    stderr
        .split(|b| *b == b'\n')
        .map(<[u8]>::trim_ascii)
        .rfind(|l| !l.is_empty() && !l.starts_with(b"note: run with `RUST_BACKTRACE="))
        .map(|l| show_line(Some(&l.to_vec())))
}
