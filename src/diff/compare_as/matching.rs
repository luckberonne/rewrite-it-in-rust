//! Pairing the elements of two lists whose order does not matter. Repeated ones count.

use std::collections::{HashMap, VecDeque};

/// Pairs tried to find a place for what is left alone. Past it the search gives up: two long lists
/// with many differences would take forever, and they differ anyway.
const MAX_TRIES: usize = 5_000_000;

/// What an element is, for finding its pair without comparing it to all the others.
#[derive(Debug, Clone, Copy)]
pub(super) struct Key {
    /// Equal for elements that are the same.
    pub(super) exact: u64,
    /// Equal for elements that are the same but for their numbers.
    pub(super) shape: u64,
    /// Its numbers in one: close for elements whose numbers are close.
    pub(super) sum: f64,
}

type Similar<'a> = &'a mut dyn FnMut(usize, usize) -> bool;

/// For each element of `old`, its pair in `new`. With `similar`, elements that are not the same may
/// be a pair: numbers within a tolerance. Then no pairing leaves fewer elements alone, unless the
/// search gives up.
pub(super) fn pair_up(
    old: &[Key],
    new: &[Key],
    similar: Option<Similar<'_>>,
) -> Vec<Option<usize>> {
    let mut places: HashMap<u64, VecDeque<usize>> = HashMap::new();
    for (j, key) in new.iter().enumerate() {
        places.entry(key.exact).or_default().push_back(j);
    }
    let mut pairs: Vec<Option<usize>> = old
        .iter()
        .map(|key| places.get_mut(&key.exact)?.pop_front())
        .collect();
    if let Some(similar) = similar {
        let mut taken = vec![None; new.len()];
        for (i, j) in pairs.iter().enumerate() {
            if let Some(j) = j {
                taken[*j] = Some(i);
            }
        }
        in_order(old, new, &mut pairs, &mut taken, similar);
        rearrange(&mut pairs, &mut taken, similar);
    }
    pairs
}

/// Pair what is left from the smallest to the largest, which settles almost every list.
fn in_order(
    old: &[Key],
    new: &[Key],
    pairs: &mut [Option<usize>],
    taken: &mut [Option<usize>],
    similar: Similar<'_>,
) {
    let order = |a: &Key, b: &Key| a.shape.cmp(&b.shape).then(a.sum.total_cmp(&b.sum));
    let mut left: Vec<usize> = (0..old.len()).filter(|i| pairs[*i].is_none()).collect();
    let mut right: Vec<usize> = (0..new.len()).filter(|j| taken[*j].is_none()).collect();
    left.sort_by(|a, b| order(&old[*a], &old[*b]));
    right.sort_by(|a, b| order(&new[*a], &new[*b]));
    let (mut x, mut y) = (0, 0);
    while let (Some(&i), Some(&j)) = (left.get(x), right.get(y)) {
        if similar(i, j) {
            (pairs[i], taken[j]) = (Some(j), Some(i));
            (x, y) = (x + 1, y + 1);
        } else if order(&old[i], &new[j]).is_lt() {
            x += 1;
        } else {
            y += 1;
        }
    }
}

/// Find a pair for the rest, moving the pairs of others if that makes room (augmenting paths).
fn rearrange(pairs: &mut [Option<usize>], taken: &mut [Option<usize>], similar: Similar<'_>) {
    let mut tries = 0;
    for start in 0..pairs.len() {
        if pairs[start].is_some() {
            continue;
        }
        // For each element of `new`, the one of `old` that got to it.
        let mut from: Vec<Option<usize>> = vec![None; taken.len()];
        let mut queue = VecDeque::from([start]);
        'search: while let Some(i) = queue.pop_front() {
            for j in 0..taken.len() {
                tries += 1;
                if tries > MAX_TRIES {
                    return;
                }
                if from[j].is_some() || !similar(i, j) {
                    continue;
                }
                from[j] = Some(i);
                if let Some(owner) = taken[j] {
                    queue.push_back(owner);
                    continue;
                }
                let mut free = Some(j);
                while let Some(j) = free {
                    let Some(i) = from[j] else { break };
                    free = pairs[i];
                    (pairs[i], taken[j]) = (Some(j), Some(i));
                }
                break 'search;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(numbers: &[f64]) -> Vec<Key> {
        numbers
            .iter()
            .map(|n| Key {
                exact: n.to_bits(),
                shape: 0,
                sum: *n,
            })
            .collect()
    }

    fn alone(old: &[f64], new: &[f64], tolerance: Option<f64>) -> usize {
        let mut close = |i: usize, j: usize| (old[i] - new[j]).abs() <= tolerance.unwrap_or(0.0);
        let similar: Option<Similar<'_>> = match tolerance {
            Some(_) => Some(&mut close),
            None => None,
        };
        let pairs = pair_up(&keys(old), &keys(new), similar);
        let mut used: Vec<usize> = pairs.iter().flatten().copied().collect();
        let count = used.len();
        used.sort_unstable();
        used.dedup();
        assert_eq!(used.len(), count, "an element was used twice");
        old.len() - count
    }

    #[test]
    fn repeated_elements_count() {
        assert_eq!(alone(&[1.0, 2.0, 1.0], &[2.0, 1.0, 1.0], None), 0);
        assert_eq!(alone(&[1.0, 1.0, 2.0], &[1.0, 2.0, 2.0], None), 1);
        assert_eq!(alone(&[f64::NAN], &[f64::NAN], None), 0);
    }

    #[test]
    fn finds_the_pairs_that_a_tolerance_allows() {
        // The equal ones have to part for all of them to have a pair.
        assert_eq!(alone(&[1.0, 1.5], &[1.5, 2.0], Some(0.5)), 0);
        assert_eq!(alone(&[1.0, 1.5], &[2.0, 2.0], Some(0.5)), 1);
        assert_eq!(alone(&[3.0, 1.0, 2.0], &[1.25, 3.25, 2.25], Some(0.25)), 0);
        assert_eq!(alone(&[1.0, 2.0], &[f64::NAN, 2.0], Some(0.25)), 1);
    }
}
