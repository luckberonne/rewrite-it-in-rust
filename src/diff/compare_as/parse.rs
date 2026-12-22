//! The parser behind [`Reading`](super::json::Reading): strict JSON, and a stack that is on the heap.

use super::json::{Error, Item, Kind, Node, is_blank};

pub(super) struct Parser<'a> {
    text: &'a [u8],
    pos: usize,
    pub(super) nodes: Vec<Node>,
    /// The lists and objects that are still open.
    open: Vec<u32>,
}

type Parsed<T> = Result<T, Error>;

impl<'a> Parser<'a> {
    pub(super) fn new(text: &'a [u8]) -> Self {
        Parser {
            text,
            pos: 0,
            nodes: Vec::new(),
            open: Vec::new(),
        }
    }

    /// The whole output as one value after another.
    pub(super) fn only_json(&mut self) -> Parsed<Vec<Item>> {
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
    pub(super) fn mixed(&mut self) -> Vec<Item> {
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
