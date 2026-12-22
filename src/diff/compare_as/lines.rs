//! Comparing the lines of two outputs in any order.

use super::matching::{Key, pair_up};
use crate::diff::FirstDiff;
use crate::diff::accept::Hash;
use crate::diff::compare::{NUMBER, same_line, show_line};

pub(super) type Lines = [Vec<u8>];

/// For each line of `old`, the one of `new` that matches it.
pub(super) fn pairs(old: &Lines, new: &Lines, tolerance: Option<f64>) -> Vec<Option<usize>> {
    let close = tolerance.is_some();
    let keys = |lines: &Lines| -> Vec<Key> { lines.iter().map(|l| key(l, close)).collect() };
    let mut similar = |i: usize, j: usize| same_line(&old[i], &new[j], tolerance);
    pair_up(&keys(old), &keys(new), close.then_some(&mut similar))
}

/// The lines of each side that have no pair.
pub(super) fn alone(pairs: &[Option<usize>], new: &Lines) -> [Vec<usize>; 2] {
    let mut left = vec![true; new.len()];
    for j in pairs.iter().flatten() {
        left[*j] = false;
    }
    [
        (0..pairs.len()).filter(|i| pairs[*i].is_none()).collect(),
        (0..new.len()).filter(|j| left[*j]).collect(),
    ]
}

pub(super) fn first_diff(
    stream: &str,
    old: &Lines,
    new: &Lines,
    tolerance: Option<f64>,
) -> Option<FirstDiff> {
    let [only_old, only_new] = alone(&pairs(old, new, tolerance), new);
    let (a, b) = (only_old.first().copied(), only_new.first().copied());
    let count = |line: &[u8], lines: &Lines| lines.iter().filter(|l| *l == line).count();
    // What the side without the line has instead of it.
    let without = |line: &[u8], has: &Lines, lacks: &Lines| match count(line, lacks) {
        0 => "<no such line>".to_string(),
        n => format!("<{n} of these {} lines>", count(line, has)),
    };
    let (shown_old, shown_new) = match (a, b) {
        (Some(a), Some(b)) => (show_line(Some(&old[a])), show_line(Some(&new[b]))),
        (Some(a), None) => (show_line(Some(&old[a])), without(&old[a], old, new)),
        (None, Some(b)) => (without(&new[b], new, old), show_line(Some(&new[b]))),
        (None, None) => return None,
    };
    Some(FirstDiff {
        stream: stream.to_string(),
        line: a.or(b).unwrap_or(0) + 1,
        offset: None,
        path: None,
        why: None,
        old: shown_old,
        new: shown_new,
    })
}

/// Identifies the difference, whatever the order of the lines.
pub(super) fn fingerprint(old: &Lines, new: &Lines, tolerance: Option<f64>) -> u64 {
    let [only_old, only_new] = alone(&pairs(old, new, tolerance), new);
    let sum = |name: &[u8], lines: &Lines, which: &[usize]| {
        which.iter().fold(0u64, |sum, i| {
            let mut hash = Hash::new();
            hash.add(Some(name));
            hash.add(Some(&lines[*i]));
            sum.wrapping_add(hash.value())
        })
    };
    sum(b"old", old, &only_old).wrapping_add(sum(b"new", new, &only_new))
}

/// The numbers only matter to find lines that are close.
fn key(line: &[u8], close: bool) -> Key {
    let (mut exact, mut shape) = (Hash::new(), Hash::new());
    exact.add(Some(line));
    if !close {
        return Key {
            exact: exact.value(),
            shape: 0,
            sum: 0.0,
        };
    }
    let (mut sum, mut last, mut weight) = (0.0, 0, 1.0);
    for m in NUMBER.find_iter(line) {
        // Not the blanks: in a column they make room for the digits.
        shape.add(Some(line[last..m.start()].trim_ascii()));
        last = m.end();
        let text = std::str::from_utf8(m.as_bytes()).ok();
        let value: Option<f64> = text.and_then(|t| t.parse().ok());
        sum += weight * value.filter(|v| v.is_finite()).unwrap_or(0.0);
        // The first number counts the most: `1 2` and `2 1` have different sums.
        weight *= 0.7;
    }
    shape.add(Some(line[last..].trim_ascii()));
    Key {
        exact: exact.value(),
        shape: shape.value(),
        sum,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &str) -> Vec<Vec<u8>> {
        text.split('\n').map(|l| l.as_bytes().to_vec()).collect()
    }

    fn differ(old: &str, new: &str, tolerance: Option<f64>) -> Option<(usize, String, String)> {
        let d = first_diff("stdout", &lines(old), &lines(new), tolerance)?;
        Some((d.line, d.old, d.new))
    }

    #[test]
    fn any_order_and_the_same_number_of_times() {
        assert_eq!(differ("a\nb\na\n", "b\na\na\n", None), None);
        let found = |old, new| {
            let (line, old, new) = differ(old, new, None).unwrap();
            format!("{line}: {old} / {new}")
        };
        assert_eq!(found("a\nb\na\n", "b\na\n"), "3: a / <1 of these 2 lines>");
        assert_eq!(found("a\n", "b\na\nb\n"), "1: <no such line> / b");
        assert_eq!(found("a\nb 1\nc\n", "c\nb 2\na\n"), "2: b 1 / b 2");
        // The last newline counts, as in any other comparison.
        assert_eq!(found("a\nb\n", "b\na"), "3:  / <no such line>");
        assert_eq!(found("", "a"), "1:  / a");
    }

    #[test]
    fn finds_lines_within_a_tolerance() {
        let same = |old, new| differ(old, new, Some(0.01)).is_none();
        assert!(same("b 2.0\na 1.0", "a 1.001\nb 2.001"));
        assert!(same("x 1.0\nx 1.009", "x 1.018\nx 1.009"));
        assert!(!same("x 1.0\nx 1.0", "x 1.0\nx 1.5"));
        assert!(!same("x 1\nx 2", "x 1\nx 3"));
        // Many lines that all need the tolerance.
        let table = |shift: f64| -> Vec<String> {
            (0..20_000)
                .map(|i| format!("row {:.4}", f64::from(i) + shift))
                .collect()
        };
        let mut new = table(1e-4);
        new.reverse();
        assert!(
            first_diff(
                "stdout",
                &lines(&table(0.0).join("\n")),
                &lines(&new.join("\n")),
                Some(1e-4)
            )
            .is_none()
        );
    }

    #[test]
    fn the_fingerprint_does_not_depend_on_the_order() {
        let of = |old, new| fingerprint(&lines(old), &lines(new), None);
        assert_eq!(of("a\nb\nc", "b\na\nd"), of("c\na\nb", "a\nd\nb"));
        assert_ne!(of("a\nb\nc", "b\na\nd"), of("a\nb\nd", "b\na\nc"));
        assert_ne!(of("a\na", "a"), of("a", "a"));
    }
}
