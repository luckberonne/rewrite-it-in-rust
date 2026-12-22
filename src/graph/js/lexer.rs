//! Just enough of a JavaScript lexer to tell an import from a comment, a string or a regex.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    /// Identifiers, keywords and numbers.
    Word,
    Punct,
    Str,
    /// A template literal without `${…}`: as good as a string.
    Template,
    /// A template literal whose value depends on what is inside `${…}`.
    ComputedTemplate,
    Regex,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Token<'a> {
    pub kind: Kind,
    /// What is between the quotes, for strings and templates.
    pub text: &'a str,
    pub start: usize,
    pub end: usize,
}

impl Token<'_> {
    pub fn is(&self, text: &str) -> bool {
        matches!(self.kind, Kind::Word | Kind::Punct) && self.text == text
    }
}

/// Templates inside templates: deeper than this is not code somebody wrote.
const MAX_DEPTH: usize = 32;

pub(super) fn lex(src: &str) -> Vec<Token<'_>> {
    let mut lexer = Lexer {
        src,
        bytes: src.as_bytes(),
        at: 0,
        out: Vec::new(),
    };
    while lexer.at < src.len() {
        lexer.code(0);
        // A `}` that closes nothing ends `code`: step over it.
        lexer.at += 1;
    }
    lexer.out
}

struct Lexer<'a> {
    src: &'a str,
    bytes: &'a [u8],
    at: usize,
    out: Vec<Token<'a>>,
}

impl Lexer<'_> {
    fn peek(&self, ahead: usize) -> u8 {
        self.bytes.get(self.at + ahead).copied().unwrap_or(0)
    }

    fn push(&mut self, kind: Kind, start: usize, (from, to): (usize, usize)) {
        // Every boundary is an ASCII byte, so the slice never splits a character.
        let text = self.src.get(from..to).unwrap_or("");
        self.out.push(Token {
            kind,
            text,
            start,
            end: self.at,
        });
    }

    /// Reads code up to the `}` that closes the block it started in, which is not consumed.
    fn code(&mut self, depth: usize) {
        let mut open = 0usize;
        while self.at < self.bytes.len() {
            let start = self.at;
            match (self.peek(0), self.peek(1)) {
                (b'/', b'/') => self.skip_until(|l| l.peek(0) == b'\n'),
                (b'/', b'*') => {
                    self.at += 2;
                    self.skip_until(|l| l.peek(0) == b'*' && l.peek(1) == b'/');
                    self.at = (self.at + 2).min(self.bytes.len());
                }
                (quote @ (b'"' | b'\''), _) => self.string(quote),
                (b'`', _) => self.template(depth),
                (b'/', _) if self.regex_can_start() => self.regex(),
                (c, _) if is_word(c) => {
                    self.skip_until(|l| !is_word(l.peek(0)));
                    self.push(Kind::Word, start, (start, self.at));
                }
                (c, _) => {
                    match c {
                        b'{' => open += 1,
                        b'}' if open == 0 => return,
                        b'}' => open -= 1,
                        _ => {}
                    }
                    self.at += 1;
                    if !c.is_ascii_whitespace() {
                        self.push(Kind::Punct, start, (start, self.at));
                    }
                }
            }
        }
    }

    fn skip_until(&mut self, done: impl Fn(&Self) -> bool) {
        while self.at < self.bytes.len() && !done(self) {
            self.at += 1;
        }
    }

    fn string(&mut self, quote: u8) {
        let start = self.at;
        self.at += 1;
        while self.at < self.bytes.len() {
            match self.peek(0) {
                b'\\' => self.at += 2,
                // An apostrophe in JSX text opens nothing that lasts more than a line.
                c if c == quote || c == b'\n' => break,
                _ => self.at += 1,
            }
        }
        let end = self.at.min(self.bytes.len());
        self.at = (end + 1).min(self.bytes.len());
        self.push(Kind::Str, start, (start + 1, end));
    }

    /// The template goes first, then the tokens of its `${…}`.
    fn template(&mut self, depth: usize) {
        let start = self.at;
        let slot = self.out.len();
        self.push(Kind::Template, start, (start, start));
        self.at += 1;
        let mut kind = Kind::Template;
        while self.at < self.bytes.len() {
            match (self.peek(0), self.peek(1)) {
                (b'\\', _) => self.at += 2,
                (b'`', _) => break,
                (b'$', b'{') if depth < MAX_DEPTH => {
                    kind = Kind::ComputedTemplate;
                    self.at += 2;
                    self.code(depth + 1);
                    self.at += 1;
                }
                _ => self.at += 1,
            }
        }
        let end = self.at.min(self.bytes.len());
        self.at = (end + 1).min(self.bytes.len());
        if let Some(token) = self.out.get_mut(slot) {
            token.kind = kind;
            token.text = self.src.get(start + 1..end).unwrap_or("");
            token.end = self.at;
        }
    }

    /// `/` divides after a value, and starts a regex anywhere else.
    fn regex_can_start(&self) -> bool {
        let Some(last) = self.out.last() else {
            return true;
        };
        match last.kind {
            Kind::Word => matches!(
                last.text,
                "return" | "typeof" | "case" | "in" | "of" | "delete" | "void" | "do" | "else"
            ),
            // `</div>` is JSX.
            Kind::Punct => !matches!(last.text, ")" | "]" | "}" | "<"),
            _ => false,
        }
    }

    fn regex(&mut self) {
        let start = self.at;
        self.at += 1;
        let mut in_class = false;
        while self.at < self.bytes.len() {
            match self.peek(0) {
                b'\\' => self.at += 1,
                b'[' => in_class = true,
                b']' => in_class = false,
                b'/' if !in_class => break,
                b'\n' => break,
                _ => {}
            }
            self.at += 1;
        }
        self.at = (self.at + 1).min(self.bytes.len());
        self.push(Kind::Regex, start, (start, start));
    }
}

fn is_word(c: u8) -> bool {
    c.is_ascii_alphanumeric() || matches!(c, b'_' | b'$' | b'#' | b'@') || c >= 0x80
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(src: &str) -> Vec<&str> {
        lex(src).iter().map(|t| t.text).collect()
    }

    #[test]
    fn skips_comments_and_keeps_strings() {
        assert_eq!(
            words("a // b 'c'\n/* d\n */ 'e//f' \"g\\\"h\""),
            ["a", "e//f", "g\\\"h"]
        );
        assert_eq!(words("/* never closed"), [""; 0]);
        assert_eq!(words("'never closed\nb"), ["never closed", "b"]);
    }

    #[test]
    fn a_regex_does_not_open_a_string() {
        assert_eq!(words("x = /['\"`]/g; y"), ["x", "=", "", "g", ";", "y"]);
        assert_eq!(words("a / b / c"), ["a", "/", "b", "/", "c"]);
        assert_eq!(words("</div>'x'"), ["<", "/", "div", ">", "x"]);
        assert_eq!(words("return /[/']/ + 'x'"), ["return", "", "+", "x"]);
    }

    #[test]
    fn templates_nest() {
        let tokens = lex("`a${`b${c}` + '}'}d` e");
        let got: Vec<(Kind, &str)> = tokens.iter().map(|t| (t.kind, t.text)).collect();
        assert_eq!(
            got,
            [
                (Kind::ComputedTemplate, "a${`b${c}` + '}'}d"),
                (Kind::ComputedTemplate, "b${c}"),
                (Kind::Word, "c"),
                (Kind::Punct, "+"),
                (Kind::Str, "}"),
                (Kind::Word, "e"),
            ]
        );
        assert_eq!(lex("`import x from './y'`").len(), 1);
    }

    #[test]
    fn survives_truncated_and_hostile_input() {
        for src in [
            "`${", "`${`${", "'\\", "/\\", "`\\", "é'ñ", "}}}", "/*", "/",
        ] {
            lex(src);
        }
        lex(&"`${".repeat(100_000));
        lex(&"{".repeat(100_000));
    }
}
