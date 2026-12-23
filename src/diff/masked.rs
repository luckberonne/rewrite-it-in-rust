//! Whether the masks of a contract leave anything of an output.

use super::DiffOptions;

/// Every letter and digit of `output` is replaced by some pattern, so what gets compared is the
/// text of the contract and not the program's. `false` when there was nothing to replace.
pub(crate) fn fully_masked(output: &[u8], stream: &str, opts: &DiffOptions) -> bool {
    let mut text = output.to_vec();
    // For each byte, whether the program printed it.
    let mut own = vec![true; text.len()];
    if !visible(&text, &own) {
        return false;
    }
    for mask in opts.replace.iter().filter(|m| m.covers(stream)) {
        let (pattern, with) = (&mask.pattern, &mask.with);
        // `$1` brings back a piece of the output. Which one doesn't matter: something is left.
        let keeps = with.contains('$');
        let mut next = Vec::with_capacity(text.len());
        let mut next_own = Vec::with_capacity(text.len());
        let mut last = 0;
        for found in pattern.captures_iter(&text) {
            let Some(whole) = found.get(0) else {
                continue;
            };
            next.extend_from_slice(&text[last..whole.start()]);
            next_own.extend_from_slice(&own[last..whole.start()]);
            found.expand(with.as_bytes(), &mut next);
            next_own.resize(next.len(), keeps);
            last = whole.end();
        }
        next.extend_from_slice(&text[last..]);
        next_own.extend_from_slice(&own[last..]);
        (text, own) = (next, next_own);
    }
    !visible(&text, &own)
}

/// Letters and digits among the program's own bytes. Bytes over 127 are parts of a letter.
fn visible(text: &[u8], own: &[bool]) -> bool {
    text.iter()
        .zip(own)
        .any(|(b, own)| *own && (b.is_ascii_alphanumeric() || !b.is_ascii()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diff::Mask;
    use regex::bytes::Regex;

    fn masked(output: &str, masks: &[(&str, &str)]) -> bool {
        let opts = DiffOptions {
            replace: masks
                .iter()
                .map(|(pattern, with)| Mask::new(Regex::new(pattern).unwrap(), (*with).to_string()))
                .collect(),
            ..DiffOptions::default()
        };
        fully_masked(output.as_bytes(), "stdout", &opts)
    }

    #[test]
    fn looks_at_what_the_masks_leave() {
        assert!(masked("bad line 3\n", &[("(?m)^(bad|pan).*$", "_")]));
        assert!(masked(
            "a 1\nb 2\n",
            &[(r"(?m)^a.*$", "one"), (r"b \d", "two")]
        ));
        // The second mask replaces what the first one wrote, and the rest.
        assert!(masked("5 ms", &[(r"\d+", "<n>"), ("<n> ms", "<time>")]));
        assert!(!masked("5 ms", &[(r"\d+", "<n>")]));
        assert!(!masked("bad line 3\nsummary\n", &[("(?m)^bad.*$", "_")]));
        assert!(!masked("año", &[("a", ""), ("o", "")]));
        assert!(!masked("id 7", &[(r"id (\d+)", "<$1>")]));
        // Nothing there, nothing hidden.
        assert!(!masked("---\n", &[(".*", "_")]));
        assert!(!masked("", &[(".*", "_")]));
        assert!(!masked("text", &[]));
    }
}
