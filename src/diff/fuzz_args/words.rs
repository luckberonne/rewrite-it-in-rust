//! `{input_word}`: a word of the input the case runs, so that an option that selects, filters or
//! searches finds something.
//!
//! A word is a run of letters and digits (any script) of at most `MAX_CHARS` characters, read
//! from the text of the input with invalid UTF-8 left out. Such a word has no quote, `%`, NUL,
//! line break or space, so it reaches every shell as it is, whatever the bytes around it were.

use crate::fuzz::Rng;

const MAX_CHARS: usize = 40;

/// What one character of a word becomes when it is altered: close to what real text has.
const ALTERED: [char; 6] = ['a', 'e', 'é', 'Z', '0', 'ñ'];

/// The distinct words of an input, in order of appearance.
pub(super) fn words(data: &[u8]) -> Vec<String> {
    let text = String::from_utf8_lossy(data);
    let mut found: Vec<String> = Vec::new();
    for word in text.split(|c: char| !c.is_alphanumeric()) {
        let n = word.chars().count();
        if n > 0 && n <= MAX_CHARS && !found.iter().any(|w| w == word) {
            found.push(word.to_string());
        }
    }
    found
}

/// A word of the input, half the time as it is, otherwise changed the way a bug in a search would
/// notice: in case, cut to a prefix, or with one character altered.
pub(super) fn pick(words: &[String], rng: &mut Rng) -> String {
    let word = rng.pick(words).clone();
    if rng.below(2) == 0 {
        return word;
    }
    let chars: Vec<char> = word.chars().collect();
    let changed = match rng.below(3) {
        0 => recase(&word, rng),
        1 if chars.len() > 1 => chars[..1 + rng.below(chars.len() - 1)].iter().collect(),
        _ => {
            let mut chars = chars;
            let at = rng.below(chars.len());
            chars[at] = *rng.pick(&ALTERED);
            chars.into_iter().collect()
        }
    };
    // `to_uppercase` of a letter can make something that is not one; keep what is safe.
    if changed.chars().all(char::is_alphanumeric) && !changed.is_empty() {
        changed
    } else {
        word
    }
}

fn recase(word: &str, rng: &mut Rng) -> String {
    match rng.below(3) {
        0 => word.to_uppercase(),
        1 => word.to_lowercase(),
        _ => {
            let mut chars = word.chars();
            let first = chars.next().map(|c| {
                if c.is_uppercase() {
                    c.to_lowercase().collect::<String>()
                } else {
                    c.to_uppercase().collect()
                }
            });
            first.unwrap_or_default() + chars.as_str()
        }
    }
}
