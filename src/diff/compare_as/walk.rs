//! Comparing two outputs that were read as JSON: value by value, whatever their layout.

use super::json::{Item, Kind, Reading, unescape};
use super::matching::{Key, pair_up};
use super::number::{self, Decimal};
use crate::diff::accept::Hash;
use crate::diff::compare::{same_line, same_number};
use std::collections::{HashMap, VecDeque};

/// Pairs of values looked at while searching which elements of a list match within a tolerance, or
/// which ones are the most alike. Past it the search gives up, and what has no pair yet is a
/// difference.
const MAX_SEARCH: usize = 20_000_000;

/// Lists in any order, one inside the other, where a tolerance still finds the pairs.
const MAX_NESTED: usize = 4;

/// Elements that are tried to show the difference with the most similar one.
const CANDIDATES: usize = 32;

/// What a match needed besides the paths of the contract.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) struct Forgiven {
    pub(crate) key_order: bool,
    pub(crate) spacing: bool,
    /// `"\u00e9"` and `"é"`.
    pub(crate) escapes: bool,
    /// `1e16` and `1e+16`.
    pub(crate) numbers: bool,
}

pub(super) enum Found {
    /// A value that differs, or that only one side has. `place` identifies the path to it.
    Value {
        old: Option<u32>,
        new: Option<u32>,
        place: u64,
    },
    /// The same for a line of text, or for a whole document.
    Item {
        old: Option<Item>,
        new: Option<Item>,
        index: usize,
    },
    /// Two numbers that match only thanks to the tolerance.
    Close { old: u32, new: u32 },
}

/// Receives what a walk finds, and says whether to go on.
type See<'s> = &'s mut dyn FnMut(Found) -> bool;

pub(super) struct Walk<'a> {
    old: &'a Reading,
    new: &'a Reading,
    tolerance: Option<f64>,
    /// Text lines may end in different blanks.
    trim: bool,
    /// By node: only when some list has no order, or for a fingerprint.
    keys: Option<[Vec<Key>; 2]>,
    /// The caller wants every difference, in a form that does not depend on the order of what has
    /// none.
    all: bool,
    pub(super) forgiven: Forgiven,
    budget: usize,
}

/// The values inside two lists or objects, in pairs.
enum Pairs {
    /// Both sides have them in the same order.
    InOrder([std::vec::IntoIter<u32>; 2]),
    Listed(std::vec::IntoIter<(Option<u32>, Option<u32>)>),
}

struct Frame {
    pairs: Pairs,
    place: u64,
    index: usize,
    any_order: bool,
}

impl<'a> Walk<'a> {
    pub(super) fn new(
        old: &'a Reading,
        new: &'a Reading,
        tolerance: Option<f64>,
        trim: bool,
    ) -> Self {
        let any_order = |r: &Reading| r.nodes.iter().any(|n| n.unordered);
        let keys = (any_order(old) && any_order(new)).then(|| [keys(old), keys(new)]);
        Walk {
            old,
            new,
            tolerance,
            trim,
            keys,
            all: false,
            forgiven: Forgiven::default(),
            budget: MAX_SEARCH,
        }
    }

    /// Every difference instead of the first one, for a fingerprint.
    pub(super) fn for_fingerprint(mut self) -> Self {
        self.all = true;
        self.keys
            .get_or_insert_with(|| [keys(self.old), keys(self.new)]);
        self
    }

    /// What a value is, whatever its layout and the order of what has none. 0: nothing.
    pub(super) fn exact(&self, side: usize, value: Option<u32>) -> u64 {
        let keys = self.keys.as_ref().map(|k| &k[side]);
        keys.zip(value)
            .and_then(|(keys, i)| keys.get(i as usize))
            .map_or(0, |k| k.exact)
    }

    pub(super) fn run(&mut self, see: See<'_>) {
        let (old, new) = (self.old, self.new);
        for index in 0..old.items.len().max(new.items.len()) {
            let pair = (old.items.get(index).copied(), new.items.get(index).copied());
            let go_on = match pair {
                (Some(Item::Json(a)), Some(Item::Json(b))) => {
                    self.forgiven.spacing |= old.blanks_before(a) != new.blanks_before(b)
                        || old.blanks_after(a) != new.blanks_after(b);
                    self.values((a, b), place(0, &position(index)), see, 0)
                }
                (Some(a @ Item::Text(..)), Some(b @ Item::Text(..)))
                    if self.same_text(old.item_text(a), new.item_text(b)) =>
                {
                    true
                }
                (old, new) => see(Found::Item { old, new, index }),
            };
            if !go_on {
                return;
            }
        }
    }

    fn same_text(&self, a: &[u8], b: &[u8]) -> bool {
        if self.trim {
            same_line(a.trim_ascii_end(), b.trim_ascii_end(), self.tolerance)
        } else {
            same_line(a, b, self.tolerance)
        }
    }

    /// Compare two values and everything in them. `false`: `see` had enough. The stack is on the
    /// heap; `nested` counts the calls that do recurse, to search pairs.
    fn values(&mut self, pair: (u32, u32), at: u64, see: See<'_>, nested: usize) -> bool {
        let mut stack: Vec<Frame> = Vec::new();
        let mut next = Some((Some(pair.0), Some(pair.1), at));
        loop {
            let (a, b, at) = match next.take() {
                Some(first) => first,
                None => {
                    let Some(frame) = stack.last_mut() else {
                        return true;
                    };
                    let Some((a, b)) = frame.pairs.next() else {
                        stack.pop();
                        continue;
                    };
                    let inner = if self.all {
                        frame.place_of(self.old, self.new, a, b)
                    } else {
                        0
                    };
                    frame.index += 1;
                    (a, b, inner)
                }
            };
            let differs = Found::Value {
                old: a,
                new: b,
                place: at,
            };
            let (Some(a), Some(b)) = (a, b) else {
                if !see(differs) {
                    return false;
                }
                continue;
            };
            if nested > 0 {
                if self.budget == 0 {
                    return false;
                }
                self.budget -= 1;
            }
            let (x, y) = (self.old.node(a), self.new.node(b));
            if x.ignored && y.ignored {
                continue;
            }
            match (x.kind, y.kind) {
                (Kind::List, Kind::List) | (Kind::Object, Kind::Object) => {
                    self.forgiven.spacing =
                        self.forgiven.spacing || !same_blanks((self.old, a), (self.new, b));
                    let any_order = x.kind == Kind::List && x.unordered && y.unordered;
                    let pairs = if any_order {
                        self.in_any_order(a, b, nested)
                    } else if x.kind == Kind::List {
                        Pairs::InOrder([kids(self.old, a), kids(self.new, b)])
                    } else {
                        self.by_key(a, b)
                    };
                    stack.push(Frame {
                        pairs,
                        place: at,
                        index: 0,
                        any_order,
                    });
                }
                (p, q) if p == q => {
                    let go_on = match self.scalar(p, a, b) {
                        Scalar::Same => true,
                        Scalar::Close => see(Found::Close { old: a, new: b }),
                        Scalar::Different => see(differs),
                    };
                    if !go_on {
                        return false;
                    }
                }
                _ => {
                    if !see(differs) {
                        return false;
                    }
                }
            }
        }
    }

    fn scalar(&mut self, kind: Kind, a: u32, b: u32) -> Scalar {
        let (x, y) = (self.old.raw(a), self.new.raw(b));
        if x == y {
            return Scalar::Same;
        }
        match kind {
            Kind::Number if number::same(x, y) => {
                self.forgiven.numbers = true;
                Scalar::Same
            }
            Kind::Number if self.tolerance.is_some_and(|t| same_number(x, y, t)) => Scalar::Close,
            Kind::Text if self.same_string(x, y) => Scalar::Same,
            _ => Scalar::Different,
        }
    }

    /// Two strings with their quotes, which may escape their characters in another way.
    fn same_string(&mut self, a: &[u8], b: &[u8]) -> bool {
        if a == b {
            return true;
        }
        let escaped = a.contains(&b'\\') || b.contains(&b'\\');
        let same = escaped && unescape(a) == unescape(b);
        self.forgiven.escapes |= same;
        same
    }

    /// The members of two objects by their keys. A key that is there twice needs two on the other
    /// side: the first goes with the first.
    fn by_key(&mut self, a: u32, b: u32) -> Pairs {
        let (old, new) = (self.old, self.new);
        let mut members = [kids(old, a), kids(new, b)];
        let (x, y) = (members[0].as_slice(), members[1].as_slice());
        let in_order = x.len() == y.len()
            && x.iter()
                .zip(y)
                .all(|(p, q)| self.same_string(old.raw_key(*p), new.raw_key(*q)));
        if in_order {
            return Pairs::InOrder(members);
        }
        let [x, y] = &mut members;
        let mut places: HashMap<_, VecDeque<u32>> = HashMap::new();
        for q in y {
            places.entry(new.key(q)).or_default().push_back(q);
        }
        let mut pairs = Vec::with_capacity(x.len());
        for p in x {
            let q = places.get_mut(&old.key(p)).and_then(VecDeque::pop_front);
            if let Some(q) = q {
                self.same_string(old.raw_key(p), new.raw_key(q));
            }
            pairs.push((Some(p), q));
        }
        let mut rest: Vec<u32> = places.into_values().flatten().collect();
        rest.sort_unstable();
        pairs.extend(rest.into_iter().map(|q| (None, Some(q))));
        self.forgiven.key_order = true;
        Pairs::Listed(pairs.into_iter())
    }

    /// The elements of two lists whose order does not matter.
    fn in_any_order(&mut self, a: u32, b: u32, nested: usize) -> Pairs {
        let (x, y) = (kids(self.old, a), kids(self.new, b));
        let (x, y) = (x.as_slice(), y.as_slice());
        let Some(keys) = &self.keys else {
            return Pairs::InOrder([kids(self.old, a), kids(self.new, b)]);
        };
        let of = |keys: &[Key], kids: &[u32]| -> Vec<Key> {
            kids.iter().map(|i| keys[*i as usize]).collect()
        };
        let (keys_x, keys_y) = (of(&keys[0], x), of(&keys[1], y));
        // With one element on each side there is nothing to choose.
        let choice = x.len().max(y.len()) > 1;
        let search = self.tolerance.is_some() && nested < MAX_NESTED && choice;
        let mut similar = |i: usize, j: usize| {
            keys_x[i].shape == keys_y[j].shape && self.alike((x[i], y[j]), nested + 1)
        };
        let mut pairs = pair_up(&keys_x, &keys_y, search.then_some(&mut similar));
        let mut left = vec![true; y.len()];
        for j in pairs.iter().flatten() {
            left[*j] = false;
        }
        let mut left: VecDeque<usize> = (0..y.len()).filter(|j| left[*j]).collect();
        if nested == 0 && !self.all {
            // Show the first one next to the most similar of the others; one difference is shown.
            let first = pairs.iter().position(Option::is_none);
            if let Some(first) = first
                && let Some(closest) = self.closest(x[first], &left, y)
            {
                pairs[first] = left.remove(closest);
            }
            for pair in pairs.iter_mut().filter(|p| p.is_none()) {
                *pair = left.pop_front();
            }
        }
        let mut listed: Vec<(Option<u32>, Option<u32>)> = x
            .iter()
            .zip(pairs)
            .map(|(p, j)| (Some(*p), j.map(|j| y[j])))
            .collect();
        listed.extend(left.into_iter().map(|j| (None, Some(y[j]))));
        Pairs::Listed(listed.into_iter())
    }

    /// Two elements match, with the tolerance.
    fn alike(&mut self, pair: (u32, u32), nested: usize) -> bool {
        let before = self.forgiven;
        let same = self.values(
            pair,
            0,
            &mut |found| matches!(found, Found::Close { .. }),
            nested,
        );
        self.forgiven = before;
        same
    }

    /// The position in `left` of the element with the fewest differences, if there is a choice.
    fn closest(&mut self, a: u32, left: &VecDeque<usize>, kids: &[u32]) -> Option<usize> {
        if left.len() < 2 {
            return None;
        }
        let before = self.forgiven;
        let mut best = (None, usize::MAX);
        for (position, j) in left.iter().enumerate().take(CANDIDATES) {
            let mut count = 0;
            self.values(
                (a, kids[*j]),
                0,
                &mut |found| {
                    count += usize::from(!matches!(found, Found::Close { .. }));
                    count < best.1
                },
                MAX_NESTED,
            );
            if count < best.1 {
                best = (Some(position), count);
            }
        }
        self.forgiven = before;
        best.0
    }
}

enum Scalar {
    Same,
    Close,
    Different,
}

impl Pairs {
    fn next(&mut self) -> Option<(Option<u32>, Option<u32>)> {
        match self {
            Pairs::InOrder([x, y]) => match (x.next(), y.next()) {
                (None, None) => None,
                pair => Some(pair),
            },
            Pairs::Listed(pairs) => pairs.next(),
        }
    }
}

impl Frame {
    /// Identifies the path to a value: the one to its parent, and its key or its position.
    fn place_of(&self, old: &Reading, new: &Reading, a: Option<u32>, b: Option<u32>) -> u64 {
        let key = a.map(|a| old.key(a)).or_else(|| b.map(|b| new.key(b)));
        match key {
            _ if self.any_order => place(self.place, b"*"),
            Some(key) if self.in_object(old, new, a, b) => place(self.place, &key),
            _ => place(self.place, &position(self.index)),
        }
    }

    fn in_object(&self, old: &Reading, new: &Reading, a: Option<u32>, b: Option<u32>) -> bool {
        a.is_some_and(|a| !old.raw_key(a).is_empty())
            || b.is_some_and(|b| !new.raw_key(b).is_empty())
    }
}

fn place(parent: u64, step: &[u8]) -> u64 {
    let mut hash = Hash::new();
    hash.add(Some(&parent.to_be_bytes()));
    hash.add(Some(step));
    hash.value()
}

/// The same bytes on every machine.
fn position(index: usize) -> [u8; 8] {
    u64::try_from(index).unwrap_or(u64::MAX).to_be_bytes()
}

fn kids(reading: &Reading, i: u32) -> std::vec::IntoIter<u32> {
    reading.children(i).collect::<Vec<_>>().into_iter()
}

/// The blanks inside two lists or objects are the same, by position: which value has them depends
/// on the order.
fn same_blanks((old, a): (&Reading, u32), (new, b): (&Reading, u32)) -> bool {
    let (mut x, mut y) = (old.children(a), new.children(b));
    loop {
        match (x.next(), y.next()) {
            (Some(p), Some(q)) => {
                if old.blanks_before(p) != new.blanks_before(q)
                    || old.blanks_after(p) != new.blanks_after(q)
                {
                    return false;
                }
            }
            (None, None) => return old.blanks_at_end(a) == new.blanks_at_end(b),
            // Not a matter of blanks.
            _ => return true,
        }
    }
}

/// What each value is, from the innermost to the outermost.
fn keys(reading: &Reading) -> Vec<Key> {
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
