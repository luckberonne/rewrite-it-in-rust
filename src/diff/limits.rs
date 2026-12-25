//! Cases where both programs ran into the same limit. Nothing was compared: what a program printed
//! before the clock or the 16 MiB cap stopped it depends on timing and buffering, so a match would
//! prove nothing and a difference would blame the port for noise. Such a case is neither.

use super::exec::{MAX_OUTPUT, RunOutput};
use super::signature::Ending;
use super::{CaseResult, DiffReport};

/// The limit both programs went over, in words. `None` if they did not both go over the same one.
pub(super) fn both(old: &RunOutput, new: &RunOutput) -> Option<String> {
    let (a, b) = (Ending::of(old), Ending::of(new));
    if a != b {
        return None;
    }
    match a {
        Ending::TimedOut => Some(match old.timed_out.zip(new.timed_out) {
            Some((x, y)) if x.time == y.time => format!("timeout of {x}"),
            _ => "timeout".to_string(),
        }),
        Ending::TooMuchOutput => Some(format!(
            "more than {} MiB of output",
            MAX_OUTPUT / (1024 * 1024)
        )),
        _ => None,
    }
}

impl DiffReport {
    /// Why some cases were not compared, for the reports. `None` when there are none.
    pub fn limited_text(&self) -> Option<String> {
        let mut limits: Vec<&str> = self
            .cases
            .iter()
            .filter_map(|c| c.limit.as_deref())
            .collect();
        let first = self.cases.iter().find(|c| c.limit.is_some())?;
        limits.sort_unstable();
        limits.dedup();
        let saved = self
            .cases
            .iter()
            .filter(|c| c.limit.is_some())
            .find_map(|c| c.fuzz.as_ref()?.saved.as_deref())
            .map_or(String::new(), |path| {
                format!(" Such a generated input is kept at `{path}`.")
            });
        Some(format!(
            "{} not compared: both programs hit the same limit ({}), e.g. `{}`. That is neither a match \
             nor a difference of the port: raise `timeout`, or give the case an input that ends.{saved}",
            self.limited,
            limits.join(", "),
            first.input
        ))
    }

    /// The headline when nothing differs but some cases were not compared.
    pub fn limited_verdict(&self) -> Option<String> {
        let compared = self.matched + self.accepted + self.known;
        (self.failed == 0 && self.limited > 0).then(|| match compared {
            0 => "Nothing was compared: every case hit a limit on both sides. That is not parity."
                .to_string(),
            n => format!(
                "No difference in the {n} cases compared, but {} more hit a limit on both sides and \
                 were not compared. That is not parity.",
                self.limited
            ),
        })
    }
}

impl CaseResult {
    /// Both programs hit the same limit, so nothing was compared.
    pub(super) fn limited(&self) -> bool {
        self.limit.is_some()
    }
}
