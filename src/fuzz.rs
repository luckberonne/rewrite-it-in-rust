//! Inputs for `cargo riir diff --fuzz`: new cases made by mutating the corpus.
//!
//! A port can match every corpus file and still be wrong everywhere else, down to one that only
//! replays the outputs it was shown. Mutated inputs are cases nobody wrote down, so a port can't
//! have been fitted to them. They cover what they cover: a pass means these inputs matched, not
//! every input.
//!
//! Everything comes from one seed, so `--seed` replays the exact same inputs.

use std::collections::HashSet;

/// Inputs are capped here, so `repeat` can't build something absurd.
const MAX_LEN: usize = 1 << 20;

/// Corpus files larger than this are not used as seeds.
pub const MAX_SEED: usize = MAX_LEN;

/// SplitMix64: tiny, fast and good enough to pick mutations. Not for anything secret.
#[derive(Debug, Clone)]
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// A number in `0..n` (`n` > 0).
    pub fn below(&mut self, n: usize) -> usize {
        (self.next_u64() % n as u64) as usize
    }

    pub fn pick<'a, T>(&mut self, items: &'a [T]) -> &'a T {
        &items[self.below(items.len())]
    }
}

/// A seed when none is given: small enough to type, and to survive a trip through JSON.
pub fn fresh_seed() -> u64 {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos() as u64);
    Rng::new(nanos ^ u64::from(std::process::id())).next_u64() % 1_000_000_000
}

/// Characters that break code written for ASCII: accents, combining marks, wide and invisible
/// characters, a byte order mark, an emoji.
const UNICODE: [&str; 12] = [
    "é",
    "ñ",
    "ß",
    "İ",
    "ı",
    "Ω",
    "日本語",
    "🦀",
    "e\u{301}",
    "\u{200b}",
    "\u{feff}",
    "\u{202e}",
];

/// Bytes that tend to matter to parsers.
const BYTES: [u8; 16] = [
    0, 0x7f, 0xff, b'\n', b'\r', b'\t', b' ', b'"', b'\'', b'\\', b',', b';', b'%', b'{', b'-',
    b'0',
];

/// Numbers at the edges: zero, signs, overflow of i32/i64/u64, floats out of range, NaN.
pub(crate) const NUMBERS: [&str; 12] = [
    "0",
    "-0",
    "-1",
    "007",
    "2147483648",
    "-9223372036854775809",
    "18446744073709551616",
    "3.14159",
    "1e309",
    "-1e-320",
    "NaN",
    "99999999999999999999999",
];

const OPS: [&str; 15] = [
    "flip a bit",
    "replace a byte",
    "insert unicode",
    "insert an invalid UTF-8 byte",
    "delete bytes",
    "duplicate bytes",
    "truncate",
    "duplicate a line",
    "drop a line",
    "swap two lines",
    "use CRLF",
    "toggle the final newline",
    "change a number",
    "splice with another file",
    "repeat the whole input",
];

/// The largest char boundary at or before `i` when `data` is UTF-8; `i` itself otherwise.
fn boundary(data: &[u8], i: usize) -> usize {
    match std::str::from_utf8(data) {
        Ok(s) => {
            let mut i = i.min(s.len());
            while !s.is_char_boundary(i) {
                i -= 1;
            }
            i
        }
        Err(_) => i.min(data.len()),
    }
}

/// Byte ranges of the lines, newline included.
fn lines(data: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    for (i, b) in data.iter().enumerate() {
        if *b == b'\n' {
            out.push((start, i + 1));
            start = i + 1;
        }
    }
    if start < data.len() {
        out.push((start, data.len()));
    }
    out
}

/// A random `[start, end)` inside `data`, at most `max` long, on char boundaries for UTF-8.
fn span(rng: &mut Rng, data: &[u8], max: usize) -> (usize, usize) {
    let start = boundary(data, rng.below(data.len() + 1));
    let end = boundary(data, start + 1 + rng.below(max));
    (start, end.max(start))
}

/// Apply one mutation. Returns false when it can't apply to this input (then nothing changed).
fn apply(op: &str, data: &mut Vec<u8>, other: &[u8], rng: &mut Rng) -> bool {
    match op {
        "flip a bit" if !data.is_empty() => {
            let i = rng.below(data.len());
            data[i] ^= 1 << rng.below(8);
        }
        "replace a byte" if !data.is_empty() => {
            let i = rng.below(data.len());
            data[i] = *rng.pick(&BYTES);
        }
        "insert unicode" => {
            let i = boundary(data, rng.below(data.len() + 1));
            let s = rng.pick(&UNICODE).as_bytes();
            data.splice(i..i, s.iter().copied());
        }
        "insert an invalid UTF-8 byte" => {
            let i = rng.below(data.len() + 1);
            // A lone continuation byte, a truncated two-byte lead, a byte never valid in UTF-8.
            data.insert(i, *rng.pick(&[0x80u8, 0xc3, 0xff]));
        }
        "delete bytes" if !data.is_empty() => {
            let (a, b) = span(rng, data, 16);
            if a == b {
                return false;
            }
            data.drain(a..b);
        }
        "duplicate bytes" if !data.is_empty() => {
            let (a, b) = span(rng, data, 32);
            let chunk = data[a..b].to_vec();
            let at = boundary(data, rng.below(data.len() + 1));
            data.splice(at..at, chunk);
        }
        "truncate" if !data.is_empty() => {
            let at = boundary(data, rng.below(data.len()));
            data.truncate(at);
        }
        "duplicate a line" | "drop a line" | "swap two lines" => {
            let ls = lines(data);
            if ls.is_empty() || (op == "swap two lines" && ls.len() < 2) {
                return false;
            }
            let (a, b) = ls[rng.below(ls.len())];
            match op {
                "duplicate a line" => {
                    let line = data[a..b].to_vec();
                    data.splice(b..b, line);
                }
                "drop a line" => {
                    data.drain(a..b);
                }
                _ => {
                    let (c, d) = ls[rng.below(ls.len())];
                    if (a, b) == (c, d) {
                        return false;
                    }
                    let (first, second) = if a < c {
                        ((a, b), (c, d))
                    } else {
                        ((c, d), (a, b))
                    };
                    let mut out = data[..first.0].to_vec();
                    out.extend_from_slice(&data[second.0..second.1]);
                    out.extend_from_slice(&data[first.1..second.0]);
                    out.extend_from_slice(&data[first.0..first.1]);
                    out.extend_from_slice(&data[second.1..]);
                    *data = out;
                }
            }
        }
        "use CRLF" if data.contains(&b'\n') && !data.windows(2).any(|w| w == b"\r\n") => {
            let mut out = Vec::with_capacity(data.len() * 2);
            for &b in data.iter() {
                if b == b'\n' {
                    out.push(b'\r');
                }
                out.push(b);
            }
            *data = out;
        }
        "toggle the final newline" => {
            if data.last() == Some(&b'\n') {
                data.pop();
            } else {
                data.push(b'\n');
            }
        }
        "change a number" => {
            let digits: Vec<usize> = (0..data.len())
                .filter(|&i| data[i].is_ascii_digit())
                .collect();
            if digits.is_empty() {
                return false;
            }
            let mut a = *rng.pick(&digits);
            while a > 0 && (data[a - 1].is_ascii_digit() || data[a - 1] == b'.') {
                a -= 1;
            }
            if a > 0 && data[a - 1] == b'-' {
                a -= 1;
            }
            let mut b = a;
            while b < data.len() && (data[b].is_ascii_digit() || data[b] == b'.' || data[b] == b'-')
            {
                b += 1;
            }
            let n = rng.pick(&NUMBERS).as_bytes();
            data.splice(a..b, n.iter().copied());
        }
        "splice with another file" if !other.is_empty() => {
            let cut = boundary(data, rng.below(data.len() + 1));
            let from = boundary(other, rng.below(other.len()));
            data.truncate(cut);
            data.extend_from_slice(&other[from..]);
        }
        "repeat the whole input" if !data.is_empty() => {
            let times = 2 + rng.below(30);
            let one = data.clone();
            for _ in 1..times {
                if data.len() + one.len() > MAX_LEN {
                    break;
                }
                data.extend_from_slice(&one);
            }
        }
        _ => return false,
    }
    data.truncate(MAX_LEN);
    true
}

/// One generated input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Mutant {
    /// Index of the seed input it came from.
    pub from: usize,
    /// What was done to it, in order.
    pub ops: Vec<&'static str>,
    pub data: Vec<u8>,
}

/// `n` inputs from the `seeds` (corpus file contents), none equal to a seed or to each other.
/// Stops early if mutations keep producing inputs already seen.
pub fn generate(seeds: &[Vec<u8>], n: usize, seed: u64) -> Vec<Mutant> {
    let mut rng = Rng::new(seed);
    let mut seen: HashSet<Vec<u8>> = seeds.iter().cloned().collect();
    let mut out = Vec::with_capacity(n);
    if seeds.is_empty() {
        return out;
    }
    // The empty input is the first edge case anyone forgets.
    if !seen.contains(&Vec::new()) && n > 0 {
        seen.insert(Vec::new());
        out.push(Mutant {
            from: 0,
            ops: vec!["empty input"],
            data: Vec::new(),
        });
    }
    let mut misses = 0;
    while out.len() < n && misses < 50 * n.max(1) {
        let from = rng.below(seeds.len());
        let other = &seeds[rng.below(seeds.len())];
        let mut data = seeds[from].clone();
        let mut ops = Vec::new();
        // Mostly one or two mutations, sometimes more: small steps keep the input plausible.
        let count = 1 + [0, 0, 0, 1, 1, 2, 3][rng.below(7)];
        for _ in 0..count {
            let op = *rng.pick(&OPS);
            if apply(op, &mut data, other, &mut rng) {
                ops.push(op);
            }
        }
        if ops.is_empty() || !seen.insert(data.clone()) {
            misses += 1;
            continue;
        }
        out.push(Mutant { from, ops, data });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const PINNED: u64 = 11_510_139_477_964_308_083;

    fn corpus() -> Vec<Vec<u8>> {
        vec![
            b"the quick brown fox\njumps over 13 lazy dogs\n".to_vec(),
            "café crème\n42\n".as_bytes().to_vec(),
        ]
    }

    #[test]
    fn same_seed_same_inputs() {
        let a = generate(&corpus(), 50, 7);
        assert_eq!(a, generate(&corpus(), 50, 7));
        assert_ne!(a, generate(&corpus(), 50, 8));
    }

    #[test]
    fn inputs_are_new_and_distinct() {
        let seeds = corpus();
        let out = generate(&seeds, 200, 1);
        assert_eq!(out.len(), 200);
        let mut seen = HashSet::new();
        for m in &out {
            assert!(
                !seeds.contains(&m.data),
                "a seed came back unchanged: {:?}",
                m.ops
            );
            assert!(seen.insert(m.data.clone()), "duplicate input");
            assert!(m.data.len() <= MAX_LEN);
            assert!(!m.ops.is_empty());
        }
        assert!(out[0].data.is_empty(), "the empty input goes first");
    }

    #[test]
    fn every_mutation_gets_used() {
        let out = generate(&corpus(), 500, 3);
        let used: HashSet<&str> = out.iter().flat_map(|m| m.ops.iter().copied()).collect();
        for op in OPS {
            assert!(used.contains(op), "never applied: {op}");
        }
    }

    #[test]
    fn utf8_mutations_keep_utf8_valid() {
        let seeds = ["añb🦀c\nsegunda línea\n".as_bytes().to_vec()];
        let mut rng = Rng::new(5);
        for op in OPS.iter().filter(|op| {
            !matches!(
                **op,
                "flip a bit" | "replace a byte" | "insert an invalid UTF-8 byte"
            )
        }) {
            for _ in 0..50 {
                let mut data = seeds[0].clone();
                apply(op, &mut data, &seeds[0], &mut rng);
                assert!(std::str::from_utf8(&data).is_ok(), "{op} broke UTF-8");
            }
        }
    }

    #[test]
    fn swapping_lines_keeps_the_bytes() {
        let mut rng = Rng::new(9);
        for _ in 0..50 {
            let mut data = b"a\nbb\nccc\ndddd".to_vec();
            if apply("swap two lines", &mut data, &[], &mut rng) {
                let mut sorted = data.clone();
                sorted.sort_unstable();
                let mut want = b"a\nbb\nccc\ndddd".to_vec();
                want.sort_unstable();
                assert_eq!(sorted, want);
            }
        }
    }

    #[test]
    fn numbers_are_replaced_whole() {
        let mut rng = Rng::new(11);
        for _ in 0..50 {
            let mut data = b"x -12.5 y".to_vec();
            assert!(apply("change a number", &mut data, &[], &mut rng));
            let s = String::from_utf8(data).unwrap();
            assert!(s.starts_with("x ") && s.ends_with(" y"), "{s}");
            assert!(!s.contains("12.5"), "{s}");
        }
    }

    /// What `--fuzz N --seed S` makes must not change from one version to the next: people replay
    /// seeds from old reports. The `[diff.fuzz]` keys use a generator of their own.
    #[test]
    fn inputs_of_a_seed_are_pinned() {
        let out = generate(&corpus(), 30, 7);
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        for m in &out {
            for b in m.data.iter().chain(b"\0") {
                hash = (hash ^ u64::from(*b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        assert_eq!(hash, PINNED, "the inputs of --seed 7 changed");
    }

    #[test]
    fn no_seeds_no_inputs() {
        assert!(generate(&[], 10, 1).is_empty());
        assert_eq!(generate(&corpus(), 0, 1).len(), 0);
    }
}
