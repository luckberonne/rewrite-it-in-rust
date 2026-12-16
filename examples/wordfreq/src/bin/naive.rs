//! A plausible-looking port with an ASCII-only assumption. It passes a quick manual test
//! on English text, and `cargo riir diff` catches it on the first accented word.
use std::collections::HashMap;

fn main() {
    let path = std::env::args().nth(1).expect("usage: wordfreq-naive <file>");
    let text = std::fs::read_to_string(path).expect("read failed");
    let lower = text.to_ascii_lowercase(); // bug 1: ignores non-ASCII case
    let words: Vec<&str> = lower
        .split(|c: char| !(c.is_ascii_alphanumeric() || c == '_')) // bug 2: "café" -> "caf"
        .filter(|w| !w.is_empty())
        .collect();
    let mut counts: HashMap<&str, usize> = HashMap::new();
    for w in &words {
        *counts.entry(w).or_default() += 1;
    }
    let mut ranked: Vec<_> = counts.iter().collect();
    ranked.sort_by(|a, b| b.1.cmp(a.1).then(a.0.cmp(b.0)));
    for (word, count) in ranked.iter().take(10) {
        println!("{count:>7} {word}");
    }
    println!("total: {} words, {} unique", words.len(), counts.len());
}
