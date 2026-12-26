//! JSON in one layout, for what prints it among other things: what `as = "json"` takes for the same
//! value gives the same text.

use super::json::{Item, Kind, Reading, unescape};
use super::number::one_spelling;

/// Deeper than this is no data, and the indentation alone would fill the memory.
const DEPTH: usize = 200;

/// With a line for each value and the keys in order. `None` when it is not one JSON value.
pub(crate) fn one_form(text: &[u8]) -> Option<Vec<u8>> {
    let reading = Reading::of(text.to_vec());
    match (&reading.error, &reading.items[..]) {
        (None, [Item::Json(root)]) => {
            let mut out = Vec::new();
            write(&reading, *root, 0, &mut out)?;
            Some(out)
        }
        _ => None,
    }
}

/// The text of a string, or as it was written when it has half of a surrogate pair.
fn string(raw: &[u8]) -> Vec<u8> {
    std::str::from_utf8(&unescape(raw))
        .ok()
        .and_then(|s| serde_json::to_vec(s).ok())
        .unwrap_or_else(|| raw.to_vec())
}

fn write(r: &Reading, i: u32, depth: usize, out: &mut Vec<u8>) -> Option<()> {
    if depth > DEPTH {
        return None;
    }
    let kind = r.node(i).kind;
    let (open, close) = match kind {
        Kind::List => (b'[', b']'),
        Kind::Object => (b'{', b'}'),
        Kind::Text => {
            out.extend(string(r.raw(i)));
            return Some(());
        }
        Kind::Number => {
            out.extend(one_spelling(r.raw(i)));
            return Some(());
        }
        Kind::Null | Kind::True | Kind::False => {
            out.extend(r.raw(i));
            return Some(());
        }
    };
    let mut children: Vec<u32> = r.children(i).collect();
    if kind == Kind::Object {
        // Two of the same name stay in their order, which decides what a reader takes.
        children.sort_by(|a, b| r.key(*a).cmp(&r.key(*b)));
    }
    let line = |depth: usize, out: &mut Vec<u8>| {
        out.push(b'\n');
        out.extend(std::iter::repeat_n(b' ', 2 * depth));
    };
    out.push(open);
    for (n, child) in children.iter().enumerate() {
        if n > 0 {
            out.push(b',');
        }
        line(depth + 1, out);
        if kind == Kind::Object {
            out.extend(string(r.raw_key(*child)));
            out.extend(b": ");
        }
        write(r, *child, depth + 1, out)?;
    }
    if !children.is_empty() {
        line(depth, out);
    }
    out.push(close);
    Some(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn form(text: &str) -> Option<String> {
        one_form(text.as_bytes()).map(|f| String::from_utf8(f).unwrap())
    }

    #[test]
    fn the_layout_is_one_and_the_values_stay() {
        assert_eq!(
            form("{\"b\":[1,1.50, null],\"a\" : {}, \"c\":\"\\u00f1\\/\"}\n").unwrap(),
            "{\n  \"a\": {},\n  \"b\": [\n    1,\n    1.5,\n    null\n  ],\n  \"c\": \"ñ/\"\n}"
        );
        for (a, b) in [
            ("1", "1.0"),
            ("9007199254740993", "9007199254740992"),
            ("{\"a\":1,\"a\":2}", "{\"a\":2,\"a\":1}"),
            ("{\"a\":1,\"a\":2}", "{\"a\":2}"),
            ("[1,2]", "[2,1]"),
            ("\"\\ud800\"", "\"\u{fffd}\""),
        ] {
            assert_ne!(form(a).unwrap(), form(b).unwrap());
        }
    }

    #[test]
    fn what_is_not_one_value_has_no_form() {
        for text in ["", "{", "a", "1 2", "{}\n{}", "{'a': 1}"] {
            assert_eq!(form(text), None, "{text}");
        }
        let deep = |n: usize| "[".repeat(n) + &"]".repeat(n);
        assert!(form(&deep(100)).is_some());
        assert_eq!(form(&deep(100_000)), None);
    }
}
