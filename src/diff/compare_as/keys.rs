//! What each value of a document is, in a few numbers: to pair the elements of lists that have no
//! order, and to identify a difference.

use super::json::{Kind, Reading, unescape};
use super::matching::Key;
use super::number::Decimal;
use crate::diff::accept::Hash;

/// What each value is, from the innermost to the outermost.
pub(super) fn keys(reading: &Reading) -> Vec<Key> {
    let mut keys = vec![
        Key {
            exact: 0,
            shape: 0,
            sum: 0.0
        };
        reading.nodes.len()
    ];
    for i in reading.all().rev() {
        keys[i as usize] = key(reading, i, &keys);
    }
    keys
}

fn key(reading: &Reading, i: u32, keys: &[Key]) -> Key {
    let node = reading.node(i);
    let one = |parts: &[&[u8]]| {
        let mut hash = Hash::new();
        for part in parts {
            hash.add(Some(part));
        }
        hash.value()
    };
    let plain = |hash: u64| Key {
        exact: hash,
        shape: hash,
        sum: 0.0,
    };
    if node.ignored {
        return plain(one(&[b"ignored"]));
    }
    let raw = reading.raw(i);
    match node.kind {
        Kind::Null | Kind::True | Kind::False => plain(one(&[raw])),
        Kind::Text => plain(one(&[b"text", &unescape(raw)])),
        Kind::Number => {
            let number = Decimal::of(raw).map_or_else(|| raw.to_vec(), |d| d.text());
            let value = std::str::from_utf8(raw).ok().and_then(|n| n.parse().ok());
            Key {
                exact: one(&[b"number", &number]),
                shape: one(&[b"number"]),
                sum: value.filter(|v: &f64| v.is_finite()).unwrap_or(0.0),
            }
        }
        Kind::List | Kind::Object => {
            let start = plain(one(&[if node.kind == Kind::List {
                b"list"
            } else {
                b"object"
            }]));
            // Adding up does not depend on the order: where it matters, the position is in the hash.
            reading
                .children(i)
                .enumerate()
                .fold(start, |all, (index, child)| {
                    let step = match node.kind {
                        Kind::Object => one(&[&reading.key(child)]),
                        _ if node.unordered => 0,
                        _ => one(&[&position(index)]),
                    };
                    let inner = keys[child as usize];
                    let with = |hash: u64| one(&[&step.to_be_bytes(), &hash.to_be_bytes()]);
                    Key {
                        exact: all.exact.wrapping_add(with(inner.exact)),
                        shape: all.shape.wrapping_add(with(inner.shape)),
                        sum: all.sum + weight(step) * inner.sum,
                    }
                })
        }
    }
}

/// From 0.5 to 1. It keeps the numbers of an element apart when they are added up: `[1, 2]` and
/// `[2, 1]` have different sums.
fn weight(step: u64) -> f64 {
    let top = u32::try_from(step >> 32).unwrap_or(0);
    0.5 + f64::from(top) / f64::from(u32::MAX) / 2.0
}

/// The same bytes on every machine.
pub(super) fn position(index: usize) -> [u8; 8] {
    u64::try_from(index).unwrap_or(u64::MAX).to_be_bytes()
}
