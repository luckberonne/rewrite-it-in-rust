//! How long a program may take on a case, and the cases where the port takes longer.

use super::{CaseSpec, DiffOptions};
use serde::Serialize;
use std::fmt;
use std::time::Duration;

/// The least that `timeout_factor` allows. A few times the 5 ms of a small program would be a race
/// against the scheduler of a busy CI runner.
const LEAST: Duration = Duration::from_secs(2);

/// How long one run may take, and why.
#[derive(Debug, Clone, Copy)]
pub(super) struct Limit {
    pub(super) time: Duration,
    /// Set when the limit comes from the original's time and not from `timeout`.
    factor: Option<f64>,
}

impl fmt::Display for Limit {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:.1}s", self.time.as_secs_f64())?;
        match self.factor {
            Some(factor) => write!(f, " (timeout_factor {factor})"),
            None => Ok(()),
        }
    }
}

/// The limits of both programs on one case.
pub(super) struct Limits {
    timeout: Duration,
    pub(super) factor: Option<f64>,
    /// The slowest run of the original so far.
    original: Duration,
}

impl Limits {
    pub(super) fn new(case: &CaseSpec, opts: &DiffOptions) -> Self {
        Limits {
            timeout: case.timeout.unwrap_or(opts.timeout),
            factor: opts.timeout_factor,
            original: Duration::ZERO,
        }
    }

    pub(super) fn original(&self) -> Limit {
        Limit {
            time: self.timeout,
            factor: None,
        }
    }

    pub(super) fn original_took(&mut self, time: Duration) {
        self.original = self.original.max(time);
    }

    pub(super) fn port(&self) -> Limit {
        let relative = self.factor.and_then(|factor| {
            // Overflows only past any timeout.
            let time = Duration::try_from_secs_f64(self.original.as_secs_f64() * factor).ok()?;
            Some((factor, time.max(LEAST))).filter(|(_, time)| *time < self.timeout)
        });
        match relative {
            Some((factor, time)) => Limit {
                time,
                factor: Some(factor),
            },
            None => self.original(),
        }
    }
}

/// A case where the port takes much longer than the original.
#[derive(Debug, Clone, Serialize)]
pub struct SlowerCase {
    pub input: String,
    pub old_ms: f64,
    pub new_ms: f64,
    /// new / old wall time.
    pub ratio: f64,
}

/// Every run of the port on a case takes at least this many times what the original takes…
const SLOWER: f64 = 2.0;
/// …and this much more. Below it, starting a process weighs more than the work.
const SLOWER_BY: Duration = Duration::from_millis(20);

/// `runs` holds the (old, new) times of a case. One run is not a measurement.
pub(super) fn much_slower(runs: &[(Duration, Duration)]) -> bool {
    runs.len() > 1
        && runs.iter().all(|(old, new)| {
            new.as_secs_f64() >= old.as_secs_f64() * SLOWER && new.saturating_sub(*old) >= SLOWER_BY
        })
}

/// `slower on 2 case(s): a.txt 5.1x (20 ms → 102 ms), …`, worst first. `None` without any.
pub fn slower_text(cases: &[SlowerCase]) -> Option<String> {
    const SHOWN: usize = 3;
    if cases.is_empty() {
        return None;
    }
    let shown: Vec<String> = cases
        .iter()
        .take(SHOWN)
        .map(|c| {
            format!(
                "{} {:.1}x ({:.0} ms → {:.0} ms)",
                c.input, c.ratio, c.old_ms, c.new_ms
            )
        })
        .collect();
    let more = match cases.len().saturating_sub(SHOWN) {
        0 => String::new(),
        more => format!(" and {more} more"),
    };
    Some(format!(
        "slower on {} case(s): {}{more}",
        cases.len(),
        shown.join(", ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MS: fn(u64) -> Duration = Duration::from_millis;

    fn port(timeout: u64, factor: Option<f64>, original: &[u64]) -> String {
        let mut limits = Limits {
            timeout: MS(timeout),
            factor,
            original: Duration::ZERO,
        };
        for ms in original {
            limits.original_took(MS(*ms));
        }
        limits.port().to_string()
    }

    #[test]
    fn the_original_sets_the_limit_within_reason() {
        assert_eq!(port(10_000, None, &[5]), "10.0s");
        assert_eq!(port(10_000, Some(3.0), &[1_500]), "4.5s (timeout_factor 3)");
        // The slowest run counts, a quick program still gets some time, and `timeout` is the most.
        assert_eq!(
            port(10_000, Some(3.0), &[900, 1_500, 800]),
            "4.5s (timeout_factor 3)"
        );
        assert_eq!(port(10_000, Some(3.0), &[5]), "2.0s (timeout_factor 3)");
        assert_eq!(port(10_000, Some(3.0), &[9_000]), "10.0s");
        assert_eq!(port(1_000, Some(3.0), &[5]), "1.0s");
        assert_eq!(port(1_000, Some(f64::MAX), &[5]), "1.0s");
    }

    #[test]
    fn slower_means_in_every_run_and_by_a_margin() {
        assert!(much_slower(&[(MS(10), MS(60)), (MS(12), MS(70))]));
        assert!(!much_slower(&[(MS(10), MS(60))]));
        assert!(!much_slower(&[(MS(10), MS(60)), (MS(60), MS(60))]));
        assert!(!much_slower(&[(MS(1), MS(5)); 3]));
        assert!(!much_slower(&[(MS(100), MS(150)); 3]));
    }

    #[test]
    fn long_lists_are_cut() {
        let case = |input: &str| SlowerCase {
            input: input.into(),
            old_ms: 10.0,
            new_ms: 50.0,
            ratio: 5.0,
        };
        let cases = ["a", "b", "c", "d", "e"].map(case);
        let text = slower_text(&cases).unwrap();
        assert!(text.starts_with("slower on 5 case(s): a 5.0x (10 ms → 50 ms), b"));
        assert!(text.ends_with("and 2 more"), "{text}");
        assert!(slower_text(&[]).is_none());
    }
}
