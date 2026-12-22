//! Port of `legacy/wordfreq.py`. Same arguments, same output, same exit codes.
use std::collections::HashMap;
use std::io::{BufWriter, Write};
use std::path::PathBuf;
use std::process::ExitCode;

mod python_word;

/// Python's `\w` on `str`: `str.isalnum()` or `_`.
// PARITY: `char::is_alphanumeric` is another set: it also accepts combining marks (U+0610) and
// symbols (🅰) that Python rejects, and follows the Unicode version of the Rust toolchain. So the
// port carries Python's own table. That of 3.15: an older Python does not know the letters added
// after its Unicode version.
fn is_word_char(c: char) -> bool {
    let after = python_word::WORD.partition_point(|&(first, _)| first <= c);
    after > 0 && c <= python_word::WORD[after - 1].1
}

fn main() -> ExitCode {
    // PARITY: a file name need not be UTF-8, and `std::env::args` panics on one that is not.
    let Some(path) = std::env::args_os().nth(1).map(PathBuf::from) else {
        eprintln!("usage: wordfreq <file>");
        return ExitCode::from(1);
    };
    let text = match std::fs::read_to_string(&path) {
        Ok(t) => t,
        Err(e) => {
            // PARITY: Python exits with status 1 on any uncaught exception.
            eprintln!("wordfreq: {}: {e}", path.display());
            return ExitCode::from(1);
        }
    };

    // `.lower()` first, then find words — same order as the original.
    let lower = text.to_lowercase();
    let words: Vec<&str> = lower.split(|c| !is_word_char(c)).filter(|w| !w.is_empty()).collect();

    let mut counts: HashMap<&str, usize> = HashMap::new();
    for w in &words {
        *counts.entry(w).or_default() += 1;
    }
    let mut ranked: Vec<(&str, usize)> = counts.iter().map(|(w, c)| (*w, *c)).collect();
    // Python: sorted(key=(-count, word)); str ordering = code point order = UTF-8 byte order.
    ranked.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(b.0)));

    let mut out = BufWriter::new(std::io::stdout().lock());
    for (word, count) in ranked.iter().take(10) {
        let _ = writeln!(out, "{count:>7} {word}");
    }
    let _ = writeln!(out, "total: {} words, {} unique", words.len(), counts.len());
    ExitCode::SUCCESS
}
