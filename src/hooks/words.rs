//! A shell command line cut into simple commands, the way a shell reads it: quotes keep a text in one
//! word, `;` `&&` `|` `&` and new lines end a command, `>` names a file written, a heredoc body is not
//! a command. It runs nothing and expands nothing: it is only enough to tell what a command names.

/// One simple command.
#[derive(Debug, Default, Clone)]
pub struct Cmd {
    /// Program and arguments, quotes removed.
    pub words: Vec<String>,
    /// Files after `>`, `>>`, `>|`, `&>`: written by the shell itself.
    pub redirects: Vec<String>,
    /// The text of heredocs given to this command (a script for `python3 -`, say).
    pub heredoc: String,
    /// Commands inside `$(…)` and backticks.
    pub subs: Vec<String>,
    /// The operators between the command before and this one: `;` (also a new line), `&&`, `||`,
    /// `|`, `&`, `(` and `)`.
    pub before: Vec<&'static str>,
}

#[derive(Default)]
struct Lexer {
    chars: Vec<char>,
    at: usize,
    out: Vec<Cmd>,
    cur: Cmd,
    between: Vec<&'static str>,
    /// `${` that are open: what is in them is part of the word.
    braces: usize,
    /// Braces are read as any other character.
    flat: bool,
    word: String,
    started: bool,
    /// What the next word is: a file written, a file read (not a path we care about), a heredoc's end mark.
    next: Next,
    ends: Vec<String>,
}

#[derive(Default, PartialEq, Clone, Copy)]
enum Next {
    #[default]
    Word,
    Written,
    Skipped,
    HeredocEnd,
}

/// The simple commands of `src`, in order.
pub fn parse(src: &str) -> Vec<Cmd> {
    read(src, false)
}

/// The same with `${…}` read as any other text, so that what looks like a command in it is one.
pub fn parse_flat(src: &str) -> Vec<Cmd> {
    read(src, true)
}

fn read(src: &str, flat: bool) -> Vec<Cmd> {
    let mut lx = Lexer {
        flat,
        chars: src.chars().collect(),
        ..Lexer::default()
    };
    while lx.at < lx.chars.len() {
        lx.step();
    }
    lx.end_command();
    lx.out
}

impl Lexer {
    fn peek(&self, n: usize) -> Option<char> {
        self.chars.get(self.at + n).copied()
    }

    fn push(&mut self, c: char) {
        self.word.push(c);
        self.started = true;
    }

    fn end_word(&mut self) {
        if !self.started {
            return;
        }
        let word = std::mem::take(&mut self.word);
        self.started = false;
        match std::mem::take(&mut self.next) {
            Next::Word => self.cur.words.push(word),
            Next::Written => self.cur.redirects.push(word),
            Next::HeredocEnd => self.ends.push(word),
            Next::Skipped => {}
        }
    }

    fn end_command(&mut self) {
        self.end_word();
        let mut cmd = std::mem::take(&mut self.cur);
        if !(cmd.words.is_empty() && cmd.redirects.is_empty() && cmd.subs.is_empty()) {
            cmd.before = std::mem::take(&mut self.between);
            self.out.push(cmd);
        }
        self.next = Next::Word;
    }

    /// An operator of `len` characters: it ends the command.
    fn operator(&mut self, operator: &'static str, len: usize) {
        self.at += len;
        self.end_command();
        self.between.push(operator);
    }

    fn step(&mut self) {
        let c = self.chars[self.at];
        match c {
            '\\' => self.backslash(),
            '\'' => self.single(),
            '"' => self.double(),
            '`' => self.backtick(),
            '$' if self.peek(1) == Some('(') => self.substitution(),
            // `$$` is the shell's process id: a `{` after it opens nothing.
            '$' if !self.flat && self.peek(1) == Some('$') => {
                self.at += 2;
                self.push('$');
                self.push('$');
            }
            // `${ cmd; }` runs commands, so a space or `|` after the brace is not a parameter.
            '$' if !self.flat
                && self.peek(1) == Some('{')
                && self.peek(2).is_some_and(|c| c != '|' && !c.is_whitespace()) =>
            {
                self.at += 2;
                self.braces += 1;
                self.push('$');
                self.push('{');
            }
            '}' if self.braces > 0 => {
                self.at += 1;
                self.braces -= 1;
                self.push('}');
            }
            // A process substitution runs in there too: `<(`, `>(` and `=(` of zsh.
            '<' | '>' | '=' if self.braces > 0 && self.peek(1) == Some('(') => self.substitution(),
            c if self.braces > 0 => {
                self.at += 1;
                self.push(c);
            }
            '#' if !self.started => self.skip_comment(),
            '\n' => {
                self.at += 1;
                self.end_command();
                // After `&&`, `||` or a pipe the line goes on.
                if !matches!(self.between.last(), Some(&("&&" | "||" | "|"))) {
                    self.between.push(";");
                }
                self.heredoc_bodies();
            }
            ';' => self.operator(";", 1),
            '(' => self.operator("(", 1),
            ')' => self.operator(")", 1),
            '|' if self.peek(1) == Some('|') => self.operator("||", 2),
            // `|&` also pipes what is written to stderr.
            '|' => self.operator("|", if self.peek(1) == Some('&') { 2 } else { 1 }),
            '&' if self.peek(1) == Some('>') => self.redirect(),
            '&' if self.peek(1) == Some('&') => self.operator("&&", 2),
            '&' => self.operator("&", 1),
            '>' | '<' => self.redirect(),
            c if c.is_whitespace() => {
                self.at += 1;
                self.end_word();
            }
            c => {
                self.at += 1;
                self.push(c);
            }
        }
    }

    fn backslash(&mut self) {
        self.at += 1;
        match self.peek(0) {
            Some('\n') => self.at += 1,
            Some(c) => {
                self.at += 1;
                self.push(c);
            }
            None => {}
        }
    }

    fn single(&mut self) {
        self.at += 1;
        self.started = true;
        while let Some(c) = self.peek(0) {
            self.at += 1;
            if c == '\'' {
                break;
            }
            self.word.push(c);
        }
    }

    fn double(&mut self) {
        self.at += 1;
        self.started = true;
        let mut raw = String::new();
        while let Some(c) = self.peek(0) {
            self.at += 1;
            match c {
                '"' => break,
                '\\' if matches!(self.peek(0), Some('"' | '\\' | '$' | '`')) => {
                    let escaped = self.peek(0).unwrap_or_default();
                    self.at += 1;
                    self.word.push(escaped);
                    raw.push(' ');
                    raw.push(' ');
                    continue;
                }
                _ => {}
            }
            self.word.push(c);
            raw.push(c);
        }
        let subs = substitutions(&raw);
        self.cur.subs.extend(subs);
    }

    fn backtick(&mut self) {
        self.at += 1;
        let mut inner = String::new();
        while let Some(c) = self.peek(0) {
            self.at += 1;
            if c == '`' {
                break;
            }
            inner.push(c);
        }
        self.cur.subs.push(inner);
        self.push('`');
    }

    /// `$( … )` with its parentheses balanced.
    fn substitution(&mut self) {
        self.at += 2;
        let mut depth = 1;
        let mut inner = String::new();
        while let Some(c) = self.peek(0) {
            self.at += 1;
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
            if depth == 0 {
                break;
            }
            inner.push(c);
        }
        self.cur.subs.push(inner);
        self.push('$');
    }

    fn skip_comment(&mut self) {
        while self.peek(0).is_some_and(|c| c != '\n') {
            self.at += 1;
        }
    }

    /// `>`, `>>`, `>|`, `&>`, `n>`, `>&n`, and the `<` family.
    fn redirect(&mut self) {
        let fd = self.started && self.word.chars().all(|c| c.is_ascii_digit());
        if fd {
            self.word.clear();
            self.started = false;
        } else {
            self.end_word();
        }
        let first = self.chars[self.at];
        if first == '&' {
            self.at += 1;
        }
        let direction = self.chars[self.at];
        self.at += 1;
        if direction == '>' {
            if matches!(self.peek(0), Some('>' | '|' | '&')) {
                self.at += 1;
            }
            self.next = Next::Written;
        } else if self.peek(0) == Some('<') && self.peek(1) == Some('<') {
            self.at += 2;
            self.next = Next::Skipped;
        } else if self.peek(0) == Some('<') {
            self.at += 1;
            if self.peek(0) == Some('-') {
                self.at += 1;
            }
            self.next = Next::HeredocEnd;
        } else {
            if self.peek(0) == Some('&') {
                self.at += 1;
            }
            self.next = Next::Skipped;
        }
    }

    /// After a new line: what the heredocs of the line just ended hold, up to their end marks.
    fn heredoc_bodies(&mut self) {
        for end in std::mem::take(&mut self.ends) {
            let mut body = String::new();
            while self.at < self.chars.len() {
                let line: String = self.chars[self.at..]
                    .iter()
                    .take_while(|c| **c != '\n')
                    .collect();
                self.at += line.chars().count() + 1;
                if line.trim() == end {
                    break;
                }
                body.push_str(&line);
                body.push('\n');
            }
            if let Some(last) = self.out.last_mut() {
                last.heredoc.push_str(&body);
            }
        }
    }
}

/// The commands inside `$(…)` and backticks of a double-quoted text.
fn substitutions(raw: &str) -> Vec<String> {
    let chars: Vec<char> = raw.chars().collect();
    let mut found = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        if chars[i] == '$' && chars.get(i + 1) == Some(&'(') {
            let mut depth = 1;
            let mut j = i + 2;
            while j < chars.len() && depth > 0 {
                match chars[j] {
                    '(' => depth += 1,
                    ')' => depth -= 1,
                    _ => {}
                }
                j += 1;
            }
            let end = if depth == 0 { j - 1 } else { j };
            found.push(chars[i + 2..end].iter().collect());
            i = j;
        } else if chars[i] == '`' {
            let end = chars[i + 1..].iter().position(|c| *c == '`');
            let end = end.map_or(chars.len(), |e| i + 1 + e);
            found.push(chars[i + 1..end].iter().collect());
            i = end + 1;
        } else {
            i += 1;
        }
    }
    found
}
