//! Make a failing input as small as it gets while it still fails.
//!
//! A mutated 40 KB file says little about a bug; the three bytes that trigger it say almost
//! everything. This is delta debugging: take pieces out, keep what still fails, start with big
//! pieces and end with single characters. Lines come first, then bracketed structure (so one-line
//! JSON shrinks too), then words, then characters. What can't be removed is made plain (`a`, `0`),
//! so whatever is left as it was, matters.
//!
//! It knows nothing about programs: the caller says whether a candidate still fails, and is the one
//! to make sure that it fails *for the same reason*. Everything is deterministic: the same input and
//! the same answers give the same result. Every accepted step is strictly simpler ([`Limits`] bounds
//! the rest), so it always ends.

mod pieces;

use pieces::{Group, chars, children, groups, items, lines, words};
use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeMap, HashSet};
use std::hash::{Hash, Hasher};
use std::ops::Range;
use std::time::Instant;

/// When to stop looking for something smaller.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Candidates to try at most. The bound that keeps results the same on any machine.
    pub runs: usize,
    /// The safety net for slow programs. A result cut short by the clock may differ next time.
    pub deadline: Option<Instant>,
}

/// Why shrinking stopped before nothing else could be removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stop {
    Runs,
    Time,
}

#[derive(Debug, Clone)]
pub struct Shrunk {
    pub data: Vec<u8>,
    /// Candidates tried.
    pub runs: usize,
    /// `None`: no single piece can be removed or made plainer.
    pub stopped: Option<Stop>,
}

/// The simplest version of `data` found for which `still_fails` says yes. The caller knows that
/// `data` itself fails, so that is not checked. Valid UTF-8 stays valid.
pub fn shrink(data: &[u8], limits: Limits, still_fails: &mut dyn FnMut(&[u8]) -> bool) -> Shrunk {
    let mut s = Shrinker {
        utf8: std::str::from_utf8(data).is_ok(),
        best: data.to_vec(),
        limits,
        runs: 0,
        seen: 0,
        stopped: None,
        tried: HashSet::new(),
        still_fails,
    };
    s.accept(Vec::new());
    // Only the length matters, or only the number of lines: three tries that can save hundreds.
    s.flatten(&FLATTEN[..2]);
    s.accept(data.iter().copied().filter(|b| *b == b'\n').collect());
    loop {
        let before = s.best.clone();
        s.remove(lines);
        s.flatten(&FLATTEN);
        s.simplify_structure();
        s.remove(words);
        s.remove(chars);
        s.rewrite_repeated();
        s.make_plain();
        if s.stopped.is_some() || s.best == before {
            break;
        }
    }
    Shrunk {
        data: s.best,
        runs: s.runs,
        stopped: s.stopped,
    }
}

/// Candidates looked at per run allowed.
const SEEN_PER_RUN: usize = 20;

/// Repeated words, and repeated characters, looked at per round. The ones that take the most space.
const REPEATED: usize = 50;

/// How far a byte is from plain text. The order of the first ones is what results converge to.
fn roughness(b: u8) -> usize {
    match b {
        b'a' => 0,
        b'0' => 1,
        b'1' => 2,
        b' ' => 3,
        b'\n' => 4,
        b'b'..=b'z' => 5,
        b'2'..=b'9' => 6,
        b'A'..=b'Z' => 7,
        b'!'..=b'~' => 8,
        0..=0x7f => 9,
        0xff => 10,
        // The two bytes of `é`.
        0xc3 | 0xa9 => 11,
        _ => 12,
    }
}

/// Shorter, or as long and plainer. No candidate can be simpler than itself through a chain of
/// others, so shrinking can't go round in circles.
fn simpler(a: &[u8], b: &[u8]) -> bool {
    let rough = |data: &[u8]| data.iter().map(|b| roughness(*b)).sum::<usize>();
    a.len() < b.len() || (a.len() == b.len() && rough(a) < rough(b))
}

/// A way to make characters plainer: what a character becomes. `None` is a byte that is not text;
/// as a result, it is the byte `0xff`.
type Plain = fn(Option<char>) -> Option<char>;

/// Tried on everything at once, the most drastic first.
const FLATTEN: [Plain; 5] = [
    |_| Some('a'),
    |c| if c == Some('\n') { c } else { Some('a') },
    |c| letters(digits(c)),
    letters,
    digits,
];

/// Tried on what is left, piece by piece. What can't be plain ASCII becomes the same few characters
/// everywhere, so that two examples of one bug end up as the same input.
const PLAIN: [Plain; 6] = [
    |_| Some('a'),
    digits,
    |c| {
        c.map(|c| match c {
            c if c.is_numeric() => '1',
            c if c.is_whitespace() || c.is_control() => ' ',
            c => c,
        })
    },
    |c| c.map(|c| c.to_ascii_lowercase()),
    |c| c.map(|c| if c.is_uppercase() { 'A' } else { c }),
    |c| c.map(|c| if c.is_ascii() { c } else { 'é' }),
];

fn letters(c: Option<char>) -> Option<char> {
    c.map(|c| if c.is_alphabetic() { 'a' } else { c })
}

fn digits(c: Option<char>) -> Option<char> {
    c.map(|c| if c.is_numeric() { '0' } else { c })
}

struct Shrinker<'a> {
    best: Vec<u8>,
    utf8: bool,
    limits: Limits,
    runs: usize,
    /// Candidates looked at, the known ones included. Bounds the work on odd inputs, such as half a
    /// million identical brackets, that produce the same candidate over and over.
    seen: usize,
    stopped: Option<Stop>,
    /// Hashes of the candidates tried: passes repeat, programs don't have to.
    tried: HashSet<u64>,
    still_fails: &'a mut dyn FnMut(&[u8]) -> bool,
}

impl Shrinker<'_> {
    /// Move to `candidate` if it is simpler and still fails.
    fn accept(&mut self, candidate: Vec<u8>) -> bool {
        if self.stopped.is_some()
            || !simpler(&candidate, &self.best)
            || (self.utf8 && std::str::from_utf8(&candidate).is_err())
        {
            return false;
        }
        self.seen += 1;
        let mut hasher = DefaultHasher::new();
        candidate.hash(&mut hasher);
        let known = !self.tried.insert(hasher.finish());
        if self.limits.deadline.is_some_and(|d| Instant::now() >= d) {
            self.stopped = Some(Stop::Time);
        } else if self.runs >= self.limits.runs || self.seen > SEEN_PER_RUN * self.limits.runs {
            self.stopped = Some(Stop::Runs);
        }
        if known || self.stopped.is_some() {
            return false;
        }
        self.runs += 1;
        if (self.still_fails)(&candidate) {
            self.best = candidate;
            return true;
        }
        false
    }

    /// Remove pieces: half of them at a time, then a quarter, down to one by one. From the end,
    /// because programs read from the start and the rest of the input is often not even reached.
    fn remove(&mut self, split: fn(&[u8]) -> Vec<Range<usize>>) {
        let data = self.best.clone();
        self.remove_from(&data, 0..data.len(), split(&data), b"");
    }

    /// Remove `pieces` of `data[whole]`, joining the ones that stay with `glue`. `data` is the best
    /// input so far.
    fn remove_from(
        &mut self,
        data: &[u8],
        whole: Range<usize>,
        mut pieces: Vec<Range<usize>>,
        glue: &[u8],
    ) {
        let mut chunk = pieces.len().div_ceil(2);
        while chunk > 0 && self.stopped.is_none() {
            let mut end = pieces.len();
            // The bytes of the chunk after this one, when it had to stay: taking out one of two
            // equal neighbours gives the same input as taking out the other.
            let mut stayed: Option<Range<usize>> = None;
            while end > 0 && self.stopped.is_none() {
                let start = end.saturating_sub(chunk);
                let span = pieces[start].start..pieces[end - 1].end;
                let same = stayed.is_some_and(|s| data[s] == data[span.clone()]);
                if !same {
                    let mut candidate = data[..whole.start].to_vec();
                    for (i, p) in pieces[..start].iter().chain(&pieces[end..]).enumerate() {
                        if i > 0 {
                            candidate.extend_from_slice(glue);
                        }
                        candidate.extend_from_slice(&data[p.clone()]);
                    }
                    candidate.extend_from_slice(&data[whole.end..]);
                    if self.accept(candidate) {
                        pieces.drain(start..end);
                        stayed = None;
                        end = start;
                        continue;
                    }
                }
                stayed = Some(span);
                end = start;
            }
            chunk /= 2;
        }
    }

    /// `best` with the characters in `at` (indexes into its characters) made plain.
    fn rewritten(&self, spans: &[Range<usize>], plain: Plain) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.best.len());
        let mut last = 0;
        for span in spans {
            out.extend_from_slice(&self.best[last..span.start]);
            let mut buf = [0; 4];
            out.extend_from_slice(plained(&self.best[span.clone()], plain, &mut buf));
            last = span.end;
        }
        out.extend_from_slice(&self.best[last..]);
        out
    }

    /// Make the whole input plain in a few tries. When only its length or its shape matters, this
    /// saves going through it one character at a time.
    fn flatten(&mut self, ways: &[Plain]) {
        for plain in ways {
            let candidate = self.rewritten(&chars(&self.best), *plain);
            self.accept(candidate);
        }
    }

    /// Take out, or make plain, every copy of a word or a character at once. In `foo = 1; bar(foo)`
    /// or `"x"` neither can change alone.
    fn rewrite_repeated(&mut self) {
        for split in [words, chars] {
            let data = self.best.clone();
            let mut count: BTreeMap<&[u8], usize> = BTreeMap::new();
            for span in split(&data) {
                *count.entry(&data[span]).or_default() += 1;
            }
            let mut repeated: Vec<_> = count.into_iter().filter(|(_, n)| *n > 1).collect();
            repeated.sort_by_key(|(piece, n)| std::cmp::Reverse(piece.len() * n));
            for (piece, _) in repeated.into_iter().take(REPEATED) {
                for with in [b"" as &[u8], b"a", b"0"] {
                    let now = self.best.clone();
                    let mut candidate = Vec::with_capacity(now.len());
                    for span in split(&now) {
                        let is_piece = now[span.clone()] == *piece;
                        candidate.extend_from_slice(if is_piece { with } else { &now[span] });
                    }
                    if self.accept(candidate) {
                        break;
                    }
                }
            }
        }
    }

    /// Make characters plain, as many at once as possible.
    fn make_plain(&mut self) {
        // A whole word is worth one character: `word` to `a`, `12345` to `0`. From the end, so that
        // the places of the words still to do don't move.
        for span in words(&self.best).into_iter().rev() {
            if span.len() == 1 {
                continue;
            }
            for with in [b"a", b"0", b"1"] {
                let mut candidate = self.best[..span.start].to_vec();
                candidate.extend_from_slice(with);
                candidate.extend_from_slice(&self.best[span.end..]);
                if self.accept(candidate) || self.stopped.is_some() {
                    break;
                }
            }
        }
        for plain in PLAIN {
            self.make_plain_with(plain);
        }
    }

    fn make_plain_with(&mut self, plain: Plain) {
        let rough = |data: &[u8]| -> Vec<Range<usize>> {
            let mut all = chars(data);
            all.retain(|c| {
                let old = &data[c.clone()];
                simpler(plained(old, plain, &mut [0; 4]), old)
            });
            all
        };
        let mut chunk = rough(&self.best).len();
        while chunk > 0 && self.stopped.is_none() {
            let spans = rough(&self.best);
            let mut end = spans.len();
            // One character of a long run of equals stands for the next one.
            let mut stayed: Option<Vec<u8>> = None;
            while end > 0 && self.stopped.is_none() {
                let start = end.saturating_sub(chunk);
                let text = self.best[spans[start].start..spans[end - 1].end].to_vec();
                if stayed.as_ref() != Some(&text) {
                    let candidate = self.rewritten(&spans[start..end], plain);
                    stayed = (!self.accept(candidate)).then_some(text);
                }
                end = start;
            }
            chunk /= 2;
        }
    }

    /// Shrink what is between brackets: fewer items, a group replaced by one inside it, brackets
    /// dropped. Cutting `[{"a":1},{"b":2}]` anywhere else breaks it, and a parser then fails for
    /// another reason.
    fn simplify_structure(&mut self) {
        let mut all = groups(&self.best);
        let mut i = 0;
        // Levels to go down at once. It doubles while it works: a bug that needs 5,000 nested
        // brackets out of 10,000 should not take 5,000 runs.
        let mut levels = 1;
        while self.stopped.is_none() {
            let Some(group) = all.get(i) else {
                break;
            };
            let multiline = self.best.trim_ascii().contains(&b'\n');
            // The lines of the input itself have had their turn.
            if levels == 1 && (i > 0 || !multiline) {
                let data = self.best.clone();
                let (pieces, glue) = items(&data, group.inside.clone());
                self.remove_from(&data, group.inside.clone(), pieces, glue);
                if self.best.len() < data.len() {
                    all = groups(&self.best);
                }
            }
            if self.lift(&all, i, levels) {
                all = groups(&self.best);
                levels *= 2;
            } else if levels > 1 {
                levels /= 2;
            } else {
                i += 1;
            }
        }
    }

    /// Replace the `i`th group by one that is `levels` inside it (always the largest one, or any
    /// when it is the next level), by its contents, or by a `0` where a value has to be.
    fn lift(&mut self, all: &[Group], i: usize, levels: usize) -> bool {
        let Some(outer) = all.get(i) else {
            return false;
        };
        let mut from = i;
        for _ in 1..levels {
            let largest = children(all, from).max_by_key(|c| all[*c].whole.len());
            let Some(largest) = largest else {
                return false;
            };
            from = largest;
        }
        let data = self.best.clone();
        let contents = (levels == 1).then(|| outer.inside.clone());
        for keep in children(all, from)
            .map(|c| all[c].whole.clone())
            .chain(contents)
        {
            let mut candidate = data[..outer.whole.start].to_vec();
            candidate.extend_from_slice(&data[keep]);
            candidate.extend_from_slice(&data[outer.whole.end..]);
            if self.accept(candidate) {
                return true;
            }
        }
        if levels > 1 || i == 0 {
            return false;
        }
        let mut candidate = data[..outer.whole.start].to_vec();
        candidate.push(b'0');
        candidate.extend_from_slice(&data[outer.whole.end..]);
        self.accept(candidate)
    }
}

/// A character, or a byte that is not text, made plain.
fn plained<'a>(bytes: &[u8], plain: Plain, buf: &'a mut [u8; 4]) -> &'a [u8] {
    let c = std::str::from_utf8(bytes)
        .ok()
        .and_then(|s| s.chars().next());
    match plain(c) {
        Some(c) => c.encode_utf8(buf).as_bytes(),
        None => b"\xff",
    }
}

#[cfg(test)]
mod tests;
