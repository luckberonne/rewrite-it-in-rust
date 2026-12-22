//! Reading an output as JSON without losing anything: numbers keep their text, repeated keys stay,
//! and nesting takes memory instead of stack. A `serde_json::Value` does none of that.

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
    start: u32,
    end: u32,
    /// Where its key is, with the quotes. Empty for elements of a list.
    key: (u32, u32),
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
    at: usize,
    what: &'static str,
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

fn is_blank(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r')
}

struct Parser<'a> {
    text: &'a [u8],
    pos: usize,
    nodes: Vec<Node>,
    /// The lists and objects that are still open.
    open: Vec<u32>,
}

type Parsed<T> = Result<T, Error>;

impl<'a> Parser<'a> {
    fn new(text: &'a [u8]) -> Self {
        Parser {
            text,
            pos: 0,
            nodes: Vec::new(),
            open: Vec::new(),
        }
    }

    /// The whole output as one value after another.
    fn only_json(&mut self) -> Parsed<Vec<Item>> {
        if u32::try_from(self.text.len()).is_err() {
            return Err(self.expected("less than 4 GiB"));
        }
        let mut items = Vec::new();
        loop {
            self.skip_blanks();
            if self.pos == self.text.len() {
                return Ok(items);
            }
            items.push(Item::Json(self.value(self.text.len())?));
            self.end_line(self.text.len())?;
        }
    }

    /// Line by line. Each byte is read a few times at most: what a value that turned out to be
    /// broken went through is only tried again one line at a time.
    fn mixed(&mut self) -> Vec<Item> {
        self.nodes.clear();
        let mut items = Vec::new();
        let Ok(len) = u32::try_from(self.text.len()) else {
            return items;
        };
        let mut start = 0;
        let mut one_line_until = 0;
        loop {
            let line_end = self.text[start..]
                .iter()
                .position(|b| *b == b'\n')
                .map_or(self.text.len(), |n| start + n);
            let mut found = None;
            if start >= one_line_until {
                found = self.value_from(start, self.text.len());
                one_line_until = self.pos;
            }
            if found.is_none() {
                found = self.value_from(start, line_end);
            }
            let end = if let Some(root) = found {
                items.push(Item::Json(root));
                self.pos
            } else {
                let to = u32::try_from(line_end).unwrap_or(len);
                items.push(Item::Text(u32::try_from(start).unwrap_or(len), to));
                line_end
            };
            if end >= self.text.len() {
                return items;
            }
            start = end + 1;
        }
    }

    /// An object or a list that starts at the line `start` and ends before `limit`, with nothing
    /// else on its lines. Leaves `pos` at the end of its last line, or where it broke.
    fn value_from(&mut self, start: usize, limit: usize) -> Option<u32> {
        let blanks = self.text[start..limit]
            .iter()
            .take_while(|b| matches!(b, b' ' | b'\t'))
            .count();
        self.pos = start + blanks;
        if !matches!(self.peek(limit), Some(b'{' | b'[')) {
            return None;
        }
        let before = self.nodes.len();
        let root = self
            .value(limit)
            .and_then(|root| self.end_line(limit).map(|()| root));
        if root.is_err() {
            self.nodes.truncate(before);
        }
        root.ok()
    }

    /// Nothing else on this line.
    fn end_line(&mut self, limit: usize) -> Parsed<()> {
        while matches!(self.peek(limit), Some(b' ' | b'\t' | b'\r')) {
            self.pos += 1;
        }
        match self.peek(limit) {
            None | Some(b'\n') => Ok(()),
            Some(_) => Err(self.expected("nothing else on the line after the value")),
        }
    }

    fn expected(&self, what: &'static str) -> Error {
        Error { at: self.pos, what }
    }

    fn peek(&self, limit: usize) -> Option<u8> {
        self.text[..limit].get(self.pos).copied()
    }

    fn skip_blanks(&mut self) {
        let rest = &self.text[self.pos..];
        self.pos += rest.iter().take_while(|b| is_blank(**b)).count();
    }

    /// Offsets fit: `only_json` checked the length.
    fn at(&self) -> u32 {
        u32::try_from(self.pos).unwrap_or(u32::MAX)
    }

    /// Read the value at `pos`.
    fn value(&mut self, limit: usize) -> Parsed<u32> {
        self.open.clear();
        let root = self.count();
        let mut key = (0, 0);
        loop {
            let start = self.at();
            let kind = self.token(limit)?;
            self.nodes.push(Node {
                kind,
                ignored: false,
                unordered: false,
                start,
                end: self.at(),
                key,
                next: self.count() + 1,
            });
            if matches!(kind, Kind::List | Kind::Object) {
                self.open.push(self.count() - 1);
                self.skip_blanks_to(limit);
                if self.peek(limit) != Some(closing(kind)) {
                    key = self.key_of(kind, limit)?;
                    continue;
                }
            }
            match self.close(limit)? {
                Some(next_key) => key = next_key,
                None => return Ok(root),
            }
        }
    }

    fn count(&self) -> u32 {
        u32::try_from(self.nodes.len()).unwrap_or(u32::MAX)
    }

    fn skip_blanks_to(&mut self, limit: usize) {
        while self.peek(limit).is_some_and(is_blank) {
            self.pos += 1;
        }
    }

    /// After a value: close what ends here. The key of the next value, or `None` when the outermost
    /// one is complete.
    fn close(&mut self, limit: usize) -> Parsed<Option<(u32, u32)>> {
        while let Some(&top) = self.open.last() {
            let kind = self.nodes[top as usize].kind;
            self.skip_blanks_to(limit);
            match self.peek(limit) {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_blanks_to(limit);
                    return self.key_of(kind, limit).map(Some);
                }
                Some(b) if b == closing(kind) => {
                    self.pos += 1;
                    let (end, next) = (self.at(), self.count());
                    let node = &mut self.nodes[top as usize];
                    (node.end, node.next) = (end, next);
                    self.open.pop();
                }
                _ if kind == Kind::List => return Err(self.expected("expected `,` or `]`")),
                _ => return Err(self.expected("expected `,` or `}`")),
            }
        }
        Ok(None)
    }

    /// The key before the next value, and its colon. Nothing in a list.
    fn key_of(&mut self, parent: Kind, limit: usize) -> Parsed<(u32, u32)> {
        if parent == Kind::List {
            return Ok((0, 0));
        }
        if self.peek(limit) != Some(b'"') {
            return Err(self.expected("expected a key in double quotes"));
        }
        let start = self.at();
        self.string(limit)?;
        let key = (start, self.at());
        self.skip_blanks_to(limit);
        if self.peek(limit) != Some(b':') {
            return Err(self.expected("expected `:`"));
        }
        self.pos += 1;
        self.skip_blanks_to(limit);
        Ok(key)
    }

    /// A scalar, or the bracket that opens a list or an object.
    fn token(&mut self, limit: usize) -> Parsed<Kind> {
        let kind = match self.peek(limit) {
            Some(b'{') => Kind::Object,
            Some(b'[') => Kind::List,
            Some(b'"') => {
                self.string(limit)?;
                return Ok(Kind::Text);
            }
            Some(b'-' | b'0'..=b'9') => {
                self.number(limit)?;
                return Ok(Kind::Number);
            }
            _ => {
                let rest = &self.text[self.pos..limit];
                for (word, kind) in [
                    (&b"null"[..], Kind::Null),
                    (b"true", Kind::True),
                    (b"false", Kind::False),
                ] {
                    if rest.starts_with(word) {
                        self.pos += word.len();
                        return Ok(kind);
                    }
                }
                return Err(self.expected("expected a value"));
            }
        };
        self.pos += 1;
        Ok(kind)
    }

    fn digits(&mut self, limit: usize) -> usize {
        let start = self.pos;
        while self.peek(limit).is_some_and(|b| b.is_ascii_digit()) {
            self.pos += 1;
        }
        self.pos - start
    }

    fn number(&mut self, limit: usize) -> Parsed<()> {
        let digit = "expected a digit";
        if self.peek(limit) == Some(b'-') {
            self.pos += 1;
        }
        if self.peek(limit) == Some(b'0') {
            self.pos += 1;
            if self.peek(limit).is_some_and(|b| b.is_ascii_digit()) {
                return Err(self.expected("a number can't start with 0"));
            }
        } else if self.digits(limit) == 0 {
            return Err(self.expected(digit));
        }
        if self.peek(limit) == Some(b'.') {
            self.pos += 1;
            if self.digits(limit) == 0 {
                return Err(self.expected(digit));
            }
        }
        if matches!(self.peek(limit), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(limit), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if self.digits(limit) == 0 {
                return Err(self.expected(digit));
            }
        }
        Ok(())
    }

    fn string(&mut self, limit: usize) -> Parsed<()> {
        self.pos += 1;
        let start = self.pos;
        let mut ascii = true;
        loop {
            match self.peek(limit) {
                Some(b'"') => break,
                Some(b'\\') => self.escape(limit)?,
                Some(b) if b < 0x20 => {
                    return Err(self.expected("a control character has to be escaped"));
                }
                Some(b) => {
                    ascii &= b.is_ascii();
                    self.pos += 1;
                }
                None => return Err(self.expected("the text has no closing quote")),
            }
        }
        if !ascii && let Err(e) = std::str::from_utf8(&self.text[start..self.pos]) {
            self.pos = start + e.valid_up_to();
            return Err(self.expected("invalid UTF-8"));
        }
        self.pos += 1;
        Ok(())
    }

    fn escape(&mut self, limit: usize) -> Parsed<()> {
        self.pos += 1;
        match self.peek(limit) {
            Some(b'"' | b'\\' | b'/' | b'b' | b'f' | b'n' | b'r' | b't') => self.pos += 1,
            Some(b'u') => {
                self.pos += 1;
                for _ in 0..4 {
                    if !self.peek(limit).is_some_and(|b| b.is_ascii_hexdigit()) {
                        return Err(self.expected("expected four hexadecimal digits"));
                    }
                    self.pos += 1;
                }
            }
            _ => return Err(self.expected("unknown escape")),
        }
        Ok(())
    }
}

fn closing(kind: Kind) -> u8 {
    if kind == Kind::List { b']' } else { b'}' }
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
