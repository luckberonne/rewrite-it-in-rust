//! Long pieces of text that two programs share, whatever the indentation.
//!
//! Text is compared without spaces and braces: a copy may be indented differently, split into one
//! literal per line, or go through `format!`, which doubles the braces.

use std::collections::HashMap;

/// Text without spaces and braces, with the way back to its lines.
#[derive(Default)]
pub(super) struct Dense {
    pub bytes: Vec<u8>,
    /// Where each line starts in `bytes`, and its number.
    lines: Vec<(usize, usize)>,
}

impl Dense {
    /// A whole file.
    pub(super) fn of(text: &[u8]) -> Self {
        let mut dense = Dense::default();
        for (i, line) in text.split(|b| *b == b'\n').enumerate() {
            dense.push(line, i + 1);
        }
        dense
    }

    /// Add text that comes from `line`.
    pub(super) fn push(&mut self, text: &[u8], line: usize) {
        self.lines.push((self.bytes.len(), line));
        self.bytes.extend(text.iter().filter(|b| is_dense(**b)));
    }

    /// The line that the byte at `at` comes from.
    pub(super) fn line(&self, at: usize) -> usize {
        let after = self.lines.partition_point(|(start, _)| *start <= at);
        after.checked_sub(1).map_or(1, |i| self.lines[i].1)
    }
}

/// Whether a byte is part of the comparison.
pub(super) fn is_dense(b: u8) -> bool {
    !b.is_ascii_whitespace() && b != b'{' && b != b'}'
}

/// The same text in a piece of the port and in another file. Places are in dense bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Match {
    /// Which of the indexed texts.
    pub text: usize,
    pub at: usize,
    pub other_at: usize,
    pub len: usize,
}

impl Match {
    pub(super) fn end(&self) -> usize {
        self.at + self.len
    }
}

const BASE: u64 = 0x0000_0100_0000_01b3;
/// Different bytes that a block needs: rulers (`-----`) and padding are in every program.
const VARIETY: usize = 8;
/// Places remembered for a block that repeats.
const REPEATS: usize = 16;

/// The texts of the port, ready to be looked for in many files.
pub(super) struct Index<'a> {
    texts: Vec<&'a [u8]>,
    /// Blocks of `size` bytes, end to end: every piece of `min` bytes holds a whole one.
    blocks: HashMap<u64, Vec<(usize, usize)>>,
    /// Which low bits the hashes have, so most places are dismissed without a lookup.
    low: Vec<bool>,
    size: usize,
    min: usize,
}

impl<'a> Index<'a> {
    /// `min` is the length, in dense bytes, from which a piece is reported.
    pub(super) fn new(texts: impl Iterator<Item = &'a Dense>, min: usize) -> Self {
        let mut index = Index {
            texts: texts.map(|t| t.bytes.as_slice()).collect(),
            blocks: HashMap::new(),
            low: vec![false; 1 << 16],
            size: min.div_ceil(2).max(1),
            min,
        };
        for (t, text) in index.texts.iter().enumerate() {
            for (n, block) in text.chunks_exact(index.size).enumerate() {
                if !is_varied(block) {
                    continue;
                }
                let hash = block.iter().fold(0, |h, b| next(h, *b));
                index.low[low_bits(hash)] = true;
                let places = index.blocks.entry(hash).or_default();
                if places.len() < REPEATS {
                    places.push((t, n * index.size));
                }
            }
        }
        index
    }

    /// The pieces of at least `min` bytes that `other` shares with the indexed texts, in the
    /// order of `other` and without overlaps there.
    pub(super) fn matches(&self, other: &[u8]) -> Vec<Match> {
        let mut found: Vec<Match> = Vec::new();
        if other.len() < self.size || self.blocks.is_empty() {
            return found;
        }
        // What the byte that leaves the window had added to the hash.
        let leaving = (0..self.size).fold(1u64, |p, _| p.wrapping_mul(BASE));
        let (mut hash, mut taken) = (0u64, 0);
        for end in 1..=other.len() {
            hash = next(hash, other[end - 1]);
            if end > self.size {
                let out = u64::from(other[end - self.size - 1]) + 1;
                hash = hash.wrapping_sub(out.wrapping_mul(leaving));
            }
            let Some(at) = end.checked_sub(self.size).filter(|at| *at >= taken) else {
                continue;
            };
            if !self.low[low_bits(hash)] {
                continue;
            }
            let places = self.blocks.get(&hash).into_iter().flatten();
            let longest = places
                .filter_map(|&(text, block)| self.grow(text, block, other, at, taken))
                .max_by_key(|m| m.len);
            if let Some(m) = longest {
                taken = m.other_at + m.len;
                found.push(m);
            }
        }
        found
    }

    /// The match around a block, if the block is really the same and the match is long enough.
    fn grow(
        &self,
        text: usize,
        block: usize,
        other: &[u8],
        at: usize,
        from: usize,
    ) -> Option<Match> {
        let mine = self.texts[text];
        let same = |a: &(&u8, &u8)| a.0 == a.1;
        let forth = mine[block..].iter().zip(&other[at..]);
        let forth = forth.take_while(same).count();
        let back = mine[..block].iter().rev().zip(other[from..at].iter().rev());
        let back = back.take_while(same).count();
        (forth >= self.size && back + forth >= self.min).then(|| Match {
            text,
            at: block - back,
            other_at: at - back,
            len: back + forth,
        })
    }
}

fn next(hash: u64, byte: u8) -> u64 {
    hash.wrapping_mul(BASE).wrapping_add(u64::from(byte) + 1)
}

fn low_bits(hash: u64) -> usize {
    usize::try_from(hash & 0xffff).unwrap_or(0)
}

fn is_varied(block: &[u8]) -> bool {
    let mut seen = [false; 256];
    for b in block {
        seen[usize::from(*b)] = true;
    }
    seen.iter().filter(|s| **s).count() >= VARIETY
}

/// Keep each stretch of the port once, with the longest match: a licence at the top of every file
/// of the original is one piece, not hundreds. `span` gives the text, start and end of an item.
pub(super) fn longest_first<T>(items: &mut Vec<T>, span: impl Fn(&T) -> (usize, usize, usize)) {
    items.sort_by_key(|i| {
        let (text, start, end) = span(i);
        (std::cmp::Reverse(end - start), text, start)
    });
    let mut kept: HashMap<usize, Vec<(usize, usize)>> = HashMap::new();
    items.retain(|i| {
        let (text, start, end) = span(i);
        let spans = kept.entry(text).or_default();
        let covered: usize = spans
            .iter()
            .map(|(s, e)| end.min(*e).saturating_sub(start.max(*s)))
            .sum();
        let new = covered * 2 < end - start;
        if new {
            spans.push((start, end));
        }
        new
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const CODE: &str = "def count(words):\n    seen = {}\n    for w in words:\n        seen[w] = seen.get(w, 0) + 1\n    return sorted(seen.items())\n";

    fn find(port: &str, original: &str, min: usize) -> Vec<Match> {
        let texts = [Dense::of(port.as_bytes())];
        Index::new(texts.iter(), min).matches(&Dense::of(original.as_bytes()).bytes)
    }

    #[test]
    fn finds_a_copy_wherever_it_is() {
        let whole = Dense::of(CODE.as_bytes()).bytes.len();
        for offset in 0..45 {
            let port = format!("{}{CODE}tail", "abcdefghijklm".repeat(4).split_at(offset).0);
            let original = format!("# {}\n{CODE}\nmain()", "z".repeat(offset * 3));
            let m = find(&port, &original, 80);
            assert_eq!(m.len(), 1, "{offset}");
            assert_eq!((m[0].at, m[0].len), (offset, whole), "{offset}");
        }
    }

    #[test]
    fn indentation_and_doubled_braces_do_not_matter() {
        let port = CODE
            .replace('\n', "\r\n\t\t")
            .replace('{', "{{")
            .replace('}', "}}");
        assert_eq!(find(&port, CODE, 60).len(), 1);
    }

    #[test]
    fn short_or_monotonous_text_is_not_a_piece() {
        let dense = Dense::of(CODE.as_bytes()).bytes.len();
        assert_eq!(find(CODE, CODE, dense).len(), 1);
        assert!(find(CODE, CODE, dense + 1).is_empty());
        let ruler = "=-".repeat(200);
        assert!(find(&ruler, &ruler, 60).is_empty());
        assert!(find("", CODE, 60).is_empty());
        assert!(find(CODE, "", 60).is_empty());
    }

    #[test]
    fn a_changed_name_splits_a_copy() {
        let original = CODE.repeat(3).replace("count", "tally");
        let m = find(&CODE.repeat(3), &original, 60);
        assert_eq!(m.len(), 3);
        assert!(
            m.windows(2)
                .all(|w| w[0].other_at + w[0].len <= w[1].other_at)
        );
    }

    #[test]
    fn repeated_text_stays_fast() {
        let text = CODE.repeat(20_000);
        let start = std::time::Instant::now();
        assert_eq!(find(&text, &text, 80).len(), 1);
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }

    #[test]
    fn each_stretch_of_the_port_is_reported_once() {
        let mut spans = vec![(0, 0, 100), (0, 10, 90), (0, 60, 200), (1, 10, 90)];
        longest_first(&mut spans, |s| *s);
        assert_eq!(spans, [(0, 60, 200), (0, 0, 100), (1, 10, 90)]);
    }

    #[test]
    fn a_place_leads_back_to_its_line() {
        let dense = Dense::of(b"ab\n\n c {d}\nef");
        assert_eq!(dense.bytes, b"abcdef");
        let lines: Vec<usize> = (0..6).map(|i| dense.line(i)).collect();
        assert_eq!(lines, [1, 1, 3, 3, 4, 4]);
        assert_eq!(Dense::default().line(0), 1);
    }
}
