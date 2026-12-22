//! How a difference is shown: what a terminal hides has to be visible, or both sides look the same.

use super::FirstDiff;

/// Characters shown per line.
const MAX: usize = 160;

/// Characters kept before the difference when it is further away than that.
const BEFORE: usize = 40;

/// Bytes shown of a binary output.
const BYTES: usize = 16;

/// A line as text. Invalid UTF-8, control characters, zero-width characters and a blank at the end
/// are escaped as in a Rust string.
pub(super) fn visible(line: &[u8]) -> String {
    let Ok(text) = std::str::from_utf8(line) else {
        return line.escape_ascii().to_string();
    };
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '\u{a0}'
            | '\u{ad}'
            | '\u{200b}'..='\u{200f}'
            | '\u{2028}'..='\u{202e}'
            | '\u{2060}'..='\u{2069}'
            | '\u{feff}' => out.extend(c.escape_unicode()),
            c if c.is_control() => out.extend(c.escape_default()),
            c => out.push(c),
        }
    }
    if out.ends_with(' ') {
        out.pop();
        out.push_str("\\x20");
    }
    out
}

/// At most `MAX` characters, from character `from` on.
fn window(text: &str, from: usize) -> String {
    let start = if from > 0 { "…" } else { "" };
    let mut rest = text.chars().skip(from);
    let shown: String = rest.by_ref().take(MAX).collect();
    let end = if rest.next().is_some() { "…" } else { "" };
    format!("{start}{shown}{end}")
}

pub(super) fn clip(text: &str) -> String {
    window(text, 0)
}

/// The two sides of a line that differs. A long one starts near the difference.
pub(super) fn pair(old: Option<&Vec<u8>>, new: Option<&Vec<u8>>) -> (String, String) {
    let text = |line: Option<&Vec<u8>>| line.map(|l| visible(l));
    let (mut a, mut b) = (text(old), text(new));
    // A tab and the text `\t` read the same: escape the backslash too.
    if a == b {
        let bytes = |line: Option<&Vec<u8>>| line.map(|l| l.escape_ascii().to_string());
        (a, b) = (bytes(old), bytes(new));
    }
    let (old, new) = (a, b);
    let from = match (&old, &new) {
        (Some(a), Some(b)) => {
            let same = a.chars().zip(b.chars()).take_while(|(x, y)| x == y).count();
            if same < MAX { 0 } else { same - BEFORE }
        }
        _ => 0,
    };
    let show = |line: Option<String>| {
        line.map_or_else(|| "<end of output>".to_string(), |l| window(&l, from))
    };
    (show(old), show(new))
}

/// Text has no NUL bytes; images, archives and UTF-16 do.
fn is_binary(lines: &[Vec<u8>]) -> bool {
    lines.iter().any(|l| l.contains(&0))
}

fn hex(output: &[u8], offset: usize) -> String {
    let Some(rest) = output.get(offset..).filter(|r| !r.is_empty()) else {
        return format!("{} bytes, ends before byte {offset}", output.len());
    };
    let shown: Vec<String> = rest
        .iter()
        .take(BYTES)
        .map(|b| format!("{b:02x}"))
        .collect();
    let more = if rest.len() > BYTES { " …" } else { "" };
    format!(
        "{} bytes, from byte {offset}: {}{more}",
        output.len(),
        shown.join(" ")
    )
}

/// The byte where the search in line `index` starts: the newline before it, which may be missing.
fn start(lines: &[Vec<u8>], index: usize) -> usize {
    let before: usize = lines.iter().take(index).map(|l| l.len() + 1).sum();
    before.saturating_sub(1)
}

/// Describe the first difference between two outputs, found in line `index`. Offsets and sizes are
/// those of the outputs after the contract's rules.
pub(super) fn describe(stream: &str, index: usize, old: &[Vec<u8>], new: &[Vec<u8>]) -> FirstDiff {
    let (offset, (shown_old, shown_new)) = if is_binary(old) || is_binary(new) {
        // Not from the top: earlier lines may differ within the float tolerance.
        let (from_old, from_new) = (start(old, index), start(new, index));
        let (old, new) = (old.join(&b'\n'), new.join(&b'\n'));
        let same = old
            .iter()
            .skip(from_old)
            .zip(new.iter().skip(from_new))
            .take_while(|(a, b)| a == b)
            .count();
        (
            Some(from_old + same),
            (hex(&old, from_old + same), hex(&new, from_new + same)),
        )
    } else {
        (None, pair(old.get(index), new.get(index)))
    };
    FirstDiff {
        stream: stream.to_string(),
        line: index + 1,
        offset,
        path: None,
        why: None,
        old: shown_old,
        new: shown_new,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines(text: &[u8]) -> Vec<Vec<u8>> {
        text.split(|b| *b == b'\n').map(<[u8]>::to_vec).collect()
    }

    #[test]
    fn hexadecimal_starts_at_the_line_that_differs() {
        let show = |index, old: &[u8], new: &[u8]| {
            let d = describe("stdout", index, &lines(old), &lines(new));
            (d.at(), d.old, d.new)
        };
        // Line 1 differs too, but a tolerance let it pass.
        let (at, old, new) = show(1, b"0.10\n\0a", b"0.1\n\0b");
        assert_eq!(at, "byte 6");
        assert_eq!(old, "7 bytes, from byte 6: 61");
        assert_eq!(new, "6 bytes, from byte 5: 62");
        let (at, _, new) = show(0, &[0; 100], &[&[0; 50][..], &[1; 50][..]].concat());
        assert_eq!(at, "byte 50");
        assert!(new.starts_with("100 bytes, from byte 50: 01 01"), "{new}");
        assert!(new.ends_with(" …"), "{new}");
        assert_eq!(show(0, b"", b"\0").1, "0 bytes, ends before byte 0");
    }

    #[test]
    fn an_escape_is_not_taken_for_the_text_that_spells_it() {
        let d = describe("stdout", 0, &lines(b"a\tb"), &lines(br"a\tb"));
        assert_eq!((&*d.old, &*d.new), (r"a\tb", r"a\\tb"));
    }

    #[test]
    fn text_keeps_its_letters() {
        assert_eq!(
            visible("año 日本 🦀 'x' \\".as_bytes()),
            "año 日本 🦀 'x' \\"
        );
        assert_eq!(visible(b"\xffa\r"), r"\xffa\r");
        assert_eq!(visible("a\u{a0}b\u{202e}".as_bytes()), r"a\u{a0}b\u{202e}");
        assert_eq!(visible(b" a  "), r" a \x20");
        assert_eq!(clip(&"é".repeat(MAX)).chars().count(), MAX);
        assert!(clip(&"é".repeat(MAX + 1)).ends_with('…'));
    }
}
