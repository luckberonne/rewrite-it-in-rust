//! Splits Python source into statements: strings, comments and brackets are respected, so text
//! that looks like an import is not one, and an import over several lines is.

/// The words that open a block.
const COMPOUND: [&str; 15] = [
    "if", "elif", "else", "try", "except", "finally", "with", "for", "while", "def", "class",
    "async", "match", "case", "cdef",
];

#[derive(Debug, PartialEq, Eq)]
pub(super) struct Statement {
    /// Column of its first character. What follows a `:` on the same line is one further in.
    pub indent: usize,
    /// Without comments, and with line breaks turned into spaces.
    pub text: String,
    pub opens_block: bool,
}

#[derive(Default)]
struct Splitter {
    out: Vec<Statement>,
    text: String,
    indent: usize,
    /// Open brackets.
    depth: usize,
}

impl Splitter {
    fn end(&mut self, opens_block: bool) {
        let text = self.text.trim();
        if !text.is_empty() {
            self.out.push(Statement {
                indent: self.indent,
                text: text.to_string(),
                opens_block,
            });
        }
        self.text.clear();
    }

    /// Is the statement so far the header of a block?
    fn is_header(&self) -> bool {
        let text = self.text.trim_start();
        let word = text
            .split(|c: char| !c.is_alphanumeric() && c != '_')
            .next()
            .unwrap_or("");
        COMPOUND.contains(&word)
    }
}

pub(super) fn statements(src: &str) -> Vec<Statement> {
    let mut splitter = Splitter::default();
    let mut rest = src;
    let mut line_start = true;
    while let Some(c) = rest.chars().next() {
        if line_start {
            let (indent, after) = indentation(rest);
            line_start = false;
            // A blank line, or one with a comment, says nothing about blocks.
            if splitter.text.is_empty() && !after.starts_with(['\n', '\r', '#']) {
                splitter.indent = indent;
            }
            rest = after;
            continue;
        }
        let mut next = &rest[c.len_utf8()..];
        match c {
            '#' => next = rest.find('\n').map_or("", |i| &rest[i..]),
            '"' | '\'' => {
                let len = string_len(rest, c);
                splitter.text.push_str(&rest[..len].replace('\n', " "));
                next = &rest[len..];
            }
            '\\' if next.starts_with(['\n', '\r']) => {
                splitter.text.push(' ');
                next = next.trim_start_matches('\r');
                next = next.strip_prefix('\n').unwrap_or(next);
            }
            '\n' => {
                if splitter.depth == 0 {
                    splitter.end(false);
                    line_start = true;
                } else {
                    splitter.text.push(' ');
                }
            }
            ';' if splitter.depth == 0 => splitter.end(false),
            ':' if splitter.depth == 0 && splitter.is_header() => {
                splitter.end(true);
                splitter.indent += 1;
            }
            _ => {
                match c {
                    '(' | '[' | '{' => splitter.depth += 1,
                    ')' | ']' | '}' => splitter.depth = splitter.depth.saturating_sub(1),
                    _ => {}
                }
                splitter.text.push(c);
            }
        }
        rest = next;
    }
    splitter.end(false);
    splitter.out
}

/// The width of the leading blanks, and what comes after them.
fn indentation(line: &str) -> (usize, &str) {
    let after = line.trim_start_matches([' ', '\t', '\u{c}']);
    let width = line[..line.len() - after.len()]
        .chars()
        .fold(0, |width, c| match c {
            '\t' => (width / 8 + 1) * 8,
            _ => width + 1,
        });
    (width, after)
}

/// The length of the string literal at the start of `src`, quotes included.
fn string_len(src: &str, quote: char) -> usize {
    let triple: String = [quote; 3].iter().collect();
    let long = src.starts_with(&triple);
    let open = if long { 3 } else { 1 };
    let mut chars = src[open..].char_indices();
    while let Some((i, c)) = chars.next() {
        let at = open + i;
        match c {
            // Even a raw string cannot end at an escaped quote.
            '\\' => {
                chars.next();
            }
            '\n' if !long => return at,
            _ if long && src[at..].starts_with(&triple) => return at + 3,
            _ if !long && c == quote => return at + 1,
            _ => {}
        }
    }
    src.len()
}
