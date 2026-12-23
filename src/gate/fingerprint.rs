//! The fingerprint of a failure: the same problem gives the same text at the next attempt.

use super::Check;
use crate::sha256::sha256;

/// Short enough to compare by eye, long enough not to collide in one loop.
const LENGTH: usize = 12;

/// A hash of what blocks the gate: the check and its facts, sorted. Nothing that moves between
/// attempts goes in (seeds, times, line numbers, counts), and a pass has the fingerprint of none.
pub(super) fn of(checks: &[Check]) -> String {
    let mut lines: Vec<String> = checks
        .iter()
        .filter(|c| c.status.blocks())
        .flat_map(|c| {
            let facts = if c.facts.is_empty() {
                vec![c.reason.clone()]
            } else {
                c.facts.clone()
            };
            facts
                .into_iter()
                .map(move |f| format!("{} {:?} {f}", c.id, c.status))
        })
        .collect();
    lines.sort();
    lines.dedup();
    sha256(lines.join("\n").as_bytes())
        .chars()
        .take(LENGTH)
        .collect()
}
