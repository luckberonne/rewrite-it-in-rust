//! Reading an output as JSON without losing anything: numbers keep their text, repeated keys stay,
//! and nesting takes memory instead of stack. A `serde_json::Value` does none of that.

use super::parse::Parser;
use std::borrow::Cow;
use std::fmt;
use std::ops::Range;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Null,
    True,
    False,
    Number,
    Text,
    List,
    Object,
}

/// A value. The ones inside it come right after it, up to `next`, so a tree is a flat vector and
/// walking it, or dropping it, never recurses.
#[derive(Debug, Clone, Copy)]
pub(super) struct Node {
    pub(super) kind: Kind,
    /// Some path in `ignore` leads here.
    pub(super) ignored: bool,
    /// Some path in `unordered` leads here.
    pub(super) unordered: bool,
    pub(super) start: u32,
    pub(super) end: u32,
    /// Where its key is, with the quotes. Empty for elements of a list.
    pub(super) key: (u32, u32),
    /// The first node after this value and everything in it.
    pub(super) next: u32,
}

/// A piece of an output, from the start of a line to the end of another.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Item {
    /// The root of a value.
    Json(u32),
    /// The bytes of a line that is not JSON.
    Text(u32, u32),
}

/// Why something is not JSON.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Error {
    pub(super) at: usize,
    pub(super) what: &'static str,
}

/// An output, read as JSON.
#[derive(Debug)]
pub(super) struct Reading {
    pub(super) text: Vec<u8>,
    pub(super) nodes: Vec<Node>,
    pub(super) items: Vec<Item>,
    /// Set when there is something else than JSON in it.
    pub(super) error: Option<Error>,
}

impl Reading {
    /// An output is JSON when it is one value after another, each with its own lines: a document,
    /// JSON Lines, or what `jq` prints. Otherwise it is text, line by line, except for the objects
    /// and lists that start and end with a line: a log with JSON in it.
    pub(super) fn of(text: Vec<u8>) -> Self {
        let mut parser = Parser::new(&text);
        let (items, error) = match parser.only_json() {
            Ok(items) => (items, None),
            Err(error) => (parser.mixed(), Some(error)),
        };
        let nodes = parser.nodes;
        Reading {
            text,
            nodes,
            items,
            error,
        }
    }

    /// All of them, as [`Reading::node`] takes them.
    pub(super) fn all(&self) -> Range<u32> {
        0..u32::try_from(self.nodes.len()).unwrap_or(u32::MAX)
    }

    pub(super) fn node(&self, i: u32) -> &Node {
        &self.nodes[i as usize]
    }

    /// The values right inside a list or an object.
    pub(super) fn children(&self, i: u32) -> impl Iterator<Item = u32> + '_ {
        let end = self.node(i).next;
        let first = Some(i + 1).filter(|c| *c < end);
        std::iter::successors(first, move |c| {
            Some(self.node(*c).next).filter(|next| *next < end)
        })
    }

    fn bytes(&self, start: u32, end: u32) -> &[u8] {
        &self.text[start as usize..end as usize]
    }

    /// A value as it was written.
    pub(super) fn raw(&self, i: u32) -> &[u8] {
        let n = self.node(i);
        self.bytes(n.start, n.end)
    }

    pub(super) fn raw_key(&self, i: u32) -> &[u8] {
        let (start, end) = self.node(i).key;
        self.bytes(start, end)
    }

    pub(super) fn key(&self, i: u32) -> Cow<'_, [u8]> {
        unescape(self.raw_key(i))
    }

    pub(super) fn line_of(&self, at: u32) -> usize {
        line_and_column(&self.text, at as usize).0
    }

    pub(super) fn start(&self, i: u32) -> u32 {
        self.node(i).start
    }

    pub(super) fn item_text(&self, item: Item) -> &[u8] {
        match item {
            Item::Json(root) => self.raw(root),
            Item::Text(start, end) => self.bytes(start, end),
        }
    }

    pub(super) fn has_json(&self) -> bool {
        self.items.iter().any(|i| matches!(i, Item::Json(_)))
    }

    /// The blanks before a value and, in an object, around the colon and before the key.
    pub(super) fn blanks_before(&self, i: u32) -> (&[u8], &[u8]) {
        let n = self.node(i);
        if n.key.0 == n.key.1 {
            return (self.blanks_until(n.start), b"");
        }
        (self.blanks_until(n.key.0), self.bytes(n.key.1, n.start))
    }

    /// The blanks before the bracket that closes a list or an object.
    pub(super) fn blanks_at_end(&self, i: u32) -> &[u8] {
        self.blanks_until(self.node(i).end - 1)
    }

    /// The blanks between a value and what follows it: a comma, a bracket or the next value.
    pub(super) fn blanks_after(&self, i: u32) -> &[u8] {
        let rest = &self.text[self.node(i).end as usize..];
        &rest[..rest.iter().take_while(|b| is_blank(**b)).count()]
    }

    fn blanks_until(&self, at: u32) -> &[u8] {
        let before = &self.text[..at as usize];
        let blanks = before.iter().rev().take_while(|b| is_blank(**b)).count();
        &before[before.len() - blanks..]
    }

    /// `line 3, column 9: expected a value`
    pub(super) fn why(&self) -> Option<String> {
        let error = self.error?;
        let (line, column) = line_and_column(&self.text, error.at);
        Some(format!("line {line}, column {column}: {error}"))
    }

    /// Where the letters and digits of the values and keys are, without the ones that belong to the
    /// syntax. Only for outputs that are all JSON.
    pub(super) fn tokens(&self) -> impl Iterator<Item = (Kind, Range<usize>)> + '_ {
        self.nodes.iter().flat_map(|n| {
            let range = |(start, end): (u32, u32)| start as usize..end as usize;
            let key = (n.key.0 < n.key.1).then(|| (Kind::Text, range(n.key)));
            let scalar = !matches!(n.kind, Kind::List | Kind::Object);
            let value = scalar.then(|| (n.kind, range((n.start, n.end))));
            key.into_iter().chain(value)
        })
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.what)
    }
}

/// Both from 1. Columns count characters.
fn line_and_column(text: &[u8], at: usize) -> (usize, usize) {
    let before = &text[..at.min(text.len())];
    let line = before.iter().filter(|b| **b == b'\n').count() + 1;
    let start = before
        .iter()
        .rposition(|b| *b == b'\n')
        .map_or(0, |i| i + 1);
    let column = String::from_utf8_lossy(&before[start..]).chars().count() + 1;
    (line, column)
}

pub(super) fn is_blank(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

/// What a string says, given with its quotes. Half of a surrogate pair has no UTF-8, and stays
/// apart from any text: it becomes the three bytes that UTF-8 reserves for it, which a valid string
/// can't contain.
pub(super) fn unescape(raw: &[u8]) -> Cow<'_, [u8]> {
    let inner = raw.get(1..raw.len().saturating_sub(1)).unwrap_or_default();
    if !inner.contains(&b'\\') {
        return Cow::Borrowed(inner);
    }
    let mut out = Vec::with_capacity(inner.len());
    let mut rest = inner;
    while let Some(i) = rest.iter().position(|b| *b == b'\\') {
        out.extend_from_slice(&rest[..i]);
        let code = rest.get(i + 1).copied().unwrap_or(b'\\');
        rest = rest.get(i + 2..).unwrap_or_default();
        match code {
            b'b' => out.push(8),
            b'f' => out.push(12),
            b'n' => out.push(b'\n'),
            b'r' => out.push(b'\r'),
            b't' => out.push(b'\t'),
            b'u' => rest = unescape_unicode(rest, &mut out),
            other => out.push(other),
        }
    }
    out.extend_from_slice(rest);
    Cow::Owned(out)
}

/// The four digits after `\u`, or both halves of a pair. Returns what is left.
fn unescape_unicode<'a>(rest: &'a [u8], out: &mut Vec<u8>) -> &'a [u8] {
    let unit = |at: &[u8]| {
        let digits = std::str::from_utf8(at.get(..4)?).ok()?;
        u32::from_str_radix(digits, 16).ok()
    };
    let Some(first) = unit(rest) else {
        return rest;
    };
    let after = &rest[4..];
    let second = after.strip_prefix(b"\\u").and_then(unit);
    if let (0xd800..=0xdbff, Some(low @ 0xdc00..=0xdfff)) = (first, second) {
        let code = 0x10000 + ((first - 0xd800) << 10) + (low - 0xdc00);
        push_char(code, out);
        return &after[6..];
    }
    push_char(first, out);
    after
}

fn push_char(code: u32, out: &mut Vec<u8>) {
    if let Some(c) = char::from_u32(code) {
        out.extend_from_slice(c.encode_utf8(&mut [0; 4]).as_bytes());
    } else {
        // 0xd800..=0xdfff
        let [_, _, high, low] = code.to_be_bytes();
        out.extend_from_slice(&[
            0xe0 | (high >> 4),
            0x80 | ((high & 0x0f) << 2) | (low >> 6),
            0x80 | (low & 0x3f),
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(text: &str) -> Reading {
        Reading::of(text.as_bytes().to_vec())
    }

    fn shape(text: &str) -> Vec<String> {
        let r = read(text);
        r.items
            .iter()
            .map(|item| {
                let shown = String::from_utf8_lossy(r.item_text(*item)).into_owned();
                match item {
                    Item::Json(_) => format!("json {shown}"),
                    Item::Text(..) => format!("text {shown}"),
                }
            })
            .collect()
    }

    /// `serde_json` decides what JSON is, up to the depth it reads and for UTF-8 without halves of
    /// a surrogate pair.
    #[test]
    fn agrees_with_serde_json_on_what_is_valid() {
        for text in [
            "{}",
            "[]",
            r#"{"a":1,"a":[2,{"b":null}],"c":{}}"#,
            r#"{"a":1,}"#,
            r#"{"a" 1}"#,
            r#"{a:1}"#,
            r#"{'a':1}"#,
            r#"{"a":1 "b":2}"#,
            "[1,2",
            "[1,,2]",
            "[1,]",
            "[1}",
            "]",
            "0",
            "-0",
            "01",
            "-",
            "1.",
            ".5",
            "1.5e+3",
            "1e",
            "+1",
            "1E5",
            "tru",
            "true",
            "nullx",
            "NaN",
            "\"a\\u00e9\\n\"",
            "\"\\x\"",
            "\"\\u12\"",
            "\"a\nb\"",
            "\"open",
            "\"é\"",
            "",
            " ",
            "\u{feff}{}",
            "[1]]",
            "{\"a\":{\"b\":[[[1.0,-2e-7,true,false,null,\"\"]]]}}",
        ] {
            let ours = read(text);
            let valid = serde_json::from_str::<serde_json::Value>(text).is_ok();
            let one = ours.error.is_none() && ours.items.len() == 1;
            assert_eq!(one, valid, "{text}: {ours:?}");
        }
        assert!(Reading::of(b"\"\xff\"".to_vec()).error.is_some());
    }

    /// The same with thousands of documents that something broke, or not.
    #[test]
    fn agrees_with_serde_json_on_mutated_documents() {
        let seeds: Vec<Vec<u8>> = [
            r#"{"a": [1, -2.5e+3, "x\ny", null], "b": {"c": true, "d": {}}}"#,
            r#"[{"id": 10, "name": "caf\u00e9 é"}, {"id": 0, "name": "\ud83e\udd80"}]"#,
            "\"text\"",
            "[[], [[1.0, 0.1], false]]\n",
        ]
        .iter()
        .map(|s| s.as_bytes().to_vec())
        .collect();
        let (mut valid, mut broken) = (0, 0);
        for m in crate::fuzz::generate(&seeds, 5000, 7) {
            let theirs = serde_json::from_slice::<serde_json::Value>(&m.data);
            if let Err(e) = &theirs {
                let e = e.to_string();
                // Limits of `serde_json`, not of JSON.
                if ["out of range", "surrogate", "hex escape"]
                    .iter()
                    .any(|l| e.contains(l))
                {
                    continue;
                }
            }
            let shown = String::from_utf8_lossy(&m.data).into_owned();
            let ours = Reading::of(m.data);
            let one = ours.error.is_none() && ours.items.len() == 1;
            assert_eq!(one, theirs.is_ok(), "{shown}: {ours:?} {theirs:?}");
            *(if one { &mut valid } else { &mut broken }) += 1;
        }
        assert!(valid > 200 && broken > 200, "{valid} {broken}");
    }

    #[test]
    fn finds_json_among_text() {
        assert_eq!(shape("{\"a\":1}\n{\"a\":2}\n").len(), 2);
        // What `jq` prints: values over several lines, one after the other.
        assert_eq!(
            shape("{\n  \"a\": 1\n}\n\"b\"\n3\n"),
            ["json {\n  \"a\": 1\n}", "json \"b\"", "json 3"]
        );
        assert_eq!(
            shape("start\n{\"a\":1}\n3\n\n[1,\n2]\n[x\ndone\n"),
            [
                "text start",
                "json {\"a\":1}",
                "text 3",
                "text ",
                "json [1,\n2]",
                "text [x",
                "text done",
                "text "
            ]
        );
        // Two values on a line are a table, not JSON.
        assert_eq!(shape("1 2\n3 4"), ["text 1 2", "text 3 4"]);
        assert_eq!(
            shape("{\"a\":1} ok\n[1]\r\n"),
            ["text {\"a\":1} ok", "json [1]", "text "]
        );
        assert!(shape(" \n\n").is_empty() && shape("").is_empty());
    }

    #[test]
    fn says_where_it_stops_being_json() {
        let why = |text: &str| read(text).why().unwrap();
        assert_eq!(
            why("{\"é\":1,}"),
            "line 1, column 8: expected a key in double quotes"
        );
        assert_eq!(why("{\n\"a\": NaN}"), "line 2, column 6: expected a value");
        assert_eq!(why("[1"), "line 1, column 3: expected `,` or `]`");
    }

    /// Lines that open something nobody closes must not make each one read the rest of the output.
    #[test]
    fn broken_nesting_takes_linear_time() {
        let started = std::time::Instant::now();
        for line in ["[\n", "{\"a\":\n", "[1,\n"] {
            let r = read(&(line.repeat(200_000) + "x"));
            assert_eq!(r.items.len(), 200_001);
            assert!(!r.has_json());
        }
        assert!(started.elapsed().as_secs() < 20);
    }

    #[test]
    fn nesting_takes_no_stack() {
        let deep = "[".repeat(1_000_000) + &"]".repeat(1_000_000);
        let r = read(&deep);
        assert!(r.error.is_none());
        assert_eq!(r.nodes.len(), 1_000_000);
    }

    #[test]
    fn decodes_escapes() {
        let decoded = |text: &str| unescape(text.as_bytes()).into_owned();
        assert_eq!(decoded(r#""caf\u00e9 \/ \"\n""#), "café / \"\n".as_bytes());
        assert_eq!(decoded(r#""\ud83e\udd80""#), "🦀".as_bytes());
        // Half a pair is not the character that stands for broken text, nor any other half.
        assert_eq!(decoded(r#""\ud83e""#), b"\xed\xa0\xbe");
        assert_ne!(decoded(r#""\ud83e""#), decoded(r#""\ufffd""#));
        assert_eq!(decoded(r#""\ud83ex""#), b"\xed\xa0\xbex");
        assert_eq!(decoded(r#""\ud83e\u0041""#), b"\xed\xa0\xbeA");
    }
}
