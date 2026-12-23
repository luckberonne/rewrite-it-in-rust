//! Rust source with the same length in three forms: as written, without comments, and without
//! comments and without the inside of strings. Positions in one are positions in the others, so a
//! pattern found in the code can be read back as written.

/// A comment and the line it starts on.
pub(crate) struct Comment {
    pub line: usize,
    pub text: String,
}

pub(crate) struct Source {
    /// Without comments, strings as written.
    pub plain: Vec<char>,
    /// Without comments and without what is inside strings and character literals.
    pub code: Vec<char>,
    pub comments: Vec<Comment>,
    /// Where each line starts, in chars.
    starts: Vec<usize>,
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

impl Source {
    pub fn new(text: &str) -> Self {
        let s: Vec<char> = text.chars().collect();
        let mut me = Source {
            plain: s.clone(),
            code: s.clone(),
            comments: Vec::new(),
            starts: std::iter::once(0)
                .chain(
                    s.iter()
                        .enumerate()
                        .filter(|(_, c)| **c == '\n')
                        .map(|(i, _)| i + 1),
                )
                .collect(),
        };
        me.mask(&s);
        me
    }

    /// The line of a position, from 1.
    pub fn line(&self, at: usize) -> usize {
        self.starts.partition_point(|&s| s <= at)
    }

    /// The position where a line starts.
    pub fn starts_of(&self, line: usize) -> usize {
        self.starts
            .get(line.saturating_sub(1))
            .copied()
            .unwrap_or(0)
    }

    /// The text of a range, in the form given.
    pub fn slice(&self, of: &[char], from: usize, to: usize) -> String {
        of[from.min(of.len())..to.min(of.len())].iter().collect()
    }

    fn blank(&mut self, from: usize, to: usize, strings_too: bool, s: &[char]) {
        for (i, ch) in s.iter().enumerate().take(to).skip(from) {
            if *ch == '\n' {
                continue;
            }
            if !strings_too {
                self.plain[i] = ' ';
            }
            self.code[i] = ' ';
        }
    }

    fn mask(&mut self, s: &[char]) {
        let mut i = 0;
        while i < s.len() {
            let (c, next) = (s[i], s.get(i + 1).copied());
            if c == '/' && next == Some('/') {
                let end = (i..s.len()).find(|&j| s[j] == '\n').unwrap_or(s.len());
                self.comment(i, end, s);
                i = end;
            } else if c == '/' && next == Some('*') {
                let end = block_end(s, i);
                self.comment(i, end, s);
                i = end;
            } else if c == 'r' && raw_start(s, i).is_some() {
                let (open, hashes) = raw_start(s, i).unwrap_or((i, 0));
                let end = raw_end(s, open + 1, hashes);
                self.blank(open + 1, end.saturating_sub(1 + hashes), true, s);
                i = end;
            } else if c == '"' {
                let end = string_end(s, i + 1);
                self.blank(i + 1, end.saturating_sub(1), true, s);
                i = end;
            } else if c == '\'' {
                i = match char_end(s, i) {
                    Some(end) => {
                        self.blank(i + 1, end - 1, true, s);
                        end
                    }
                    None => i + 1,
                };
            } else {
                i += 1;
            }
        }
    }

    fn comment(&mut self, from: usize, to: usize, s: &[char]) {
        let text: String = s[from..to].iter().collect();
        self.comments.push(Comment {
            line: self.line(from),
            text,
        });
        self.blank(from, to, false, s);
    }
}

fn block_end(s: &[char], from: usize) -> usize {
    let (mut depth, mut i) = (0usize, from);
    while i < s.len() {
        if s[i] == '/' && s.get(i + 1) == Some(&'*') {
            depth += 1;
            i += 2;
        } else if s[i] == '*' && s.get(i + 1) == Some(&'/') {
            depth -= 1;
            i += 2;
            if depth == 0 {
                return i;
            }
        } else {
            i += 1;
        }
    }
    s.len()
}

/// `r"`, `r#"`, `br"`: where the quote is and how many hashes.
fn raw_start(s: &[char], at: usize) -> Option<(usize, usize)> {
    let before = at.checked_sub(1).map(|i| s[i]);
    let prefixed = matches!(before, Some('b' | 'c'));
    let word_before = at.checked_sub(if prefixed { 2 } else { 1 }).map(|i| s[i]);
    if word_before.is_some_and(is_ident) || (!prefixed && before.is_some_and(is_ident)) {
        return None;
    }
    let mut j = at + 1;
    while s.get(j) == Some(&'#') {
        j += 1;
    }
    (s.get(j) == Some(&'"')).then_some((j, j - at - 1))
}

fn raw_end(s: &[char], from: usize, hashes: usize) -> usize {
    let mut i = from;
    while i < s.len() {
        if s[i] == '"' && (0..hashes).all(|h| s.get(i + 1 + h) == Some(&'#')) {
            return i + 1 + hashes;
        }
        i += 1;
    }
    s.len()
}

/// After the closing quote of the string whose text starts at `from`.
fn string_end(s: &[char], from: usize) -> usize {
    let mut i = from;
    while i < s.len() {
        match s[i] {
            '\\' => i += 2,
            '"' => return i + 1,
            _ => i += 1,
        }
    }
    s.len()
}

/// After the closing quote of a character literal, or `None` for a lifetime.
fn char_end(s: &[char], at: usize) -> Option<usize> {
    if s.get(at + 1) == Some(&'\\') {
        let close = (at + 3..s.len().min(at + 12)).find(|&j| s[j] == '\'')?;
        return Some(close + 1);
    }
    (s.get(at + 2) == Some(&'\'') && s.get(at + 1) != Some(&'\'')).then_some(at + 3)
}

/// The position after the delimiter that closes the one at `open` (`(`, `[` or `{`), in code.
pub(crate) fn close_of(code: &[char], open: usize) -> usize {
    let (mut depth, mut i) = (0usize, open);
    while i < code.len() {
        match code[i] {
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    code.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_forms_have_one_length_and_one_set_of_lines() {
        let text = "let a = \"x // y\"; // todo\nlet b = r#\"/* \"z\" */\"#; /* a\nb */ let c = '\"'; fn f<'a>() {}\n";
        let s = Source::new(text);
        assert_eq!(s.plain.len(), text.chars().count());
        assert_eq!(s.code.len(), s.plain.len());
        let plain: String = s.plain.iter().collect();
        assert!(plain.contains("\"x // y\"") && !plain.contains("todo"));
        let code: String = s.code.iter().collect();
        assert!(!code.contains("x // y") && code.contains("fn f<'a>() {}"));
        assert_eq!(s.comments.len(), 2);
        assert_eq!(s.comments[1].line, 2);
        assert_eq!(s.line(text.find("fn f").unwrap()), 3);
    }

    #[test]
    fn a_closing_delimiter_is_found_through_nested_ones() {
        let s = Source::new("assert_eq!(f(a, (b)), [1, 2]);");
        let open = s.code.iter().position(|c| *c == '(').unwrap();
        let end = close_of(&s.code, open);
        assert_eq!(s.slice(&s.plain, open, end), "(f(a, (b)), [1, 2])");
    }
}
