//! Rust source as text: comments, literals, test items and FFI items, without a parser.

use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

/// Runs on stripped code, where the ABI string `"C"` has been blanked to `" "`. With the group, it
/// is a function pointer type (`extern "C" fn(i32)`), not an item: those have a name after `fn`.
static RE_FFI: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bextern\s+"[^"]*"(\s*fn\s*\()?|\bno_mangle\b"#).unwrap());

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// A string literal, as the program sees it.
pub(super) struct Literal {
    /// Where its opening quote is in the stripped code.
    pub at: usize,
    /// The line it starts on, from 1.
    pub line: usize,
    pub text: String,
}

/// Replace comments and the contents of string/char literals with spaces,
/// keeping newlines so line numbers survive.
pub fn strip_comments_and_strings(src: &str) -> String {
    strip(src).0
}

/// The stripped code, and the string literals taken out of it.
pub(super) fn strip(src: &str) -> (String, Vec<Literal>) {
    let s: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let mut literals: Vec<Literal> = Vec::new();
    let mut literal = |out: &str, text: String| {
        let at = out.len() - 1;
        let (from, line) = literals.last().map_or((0, 1), |l| (l.at, l.line));
        let line = line + out[from..at].matches('\n').count();
        literals.push(Literal { at, line, text });
    };
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        let next = s.get(i + 1).copied();
        // Line comment
        if c == '/' && next == Some('/') {
            while i < s.len() && s[i] != '\n' {
                i += 1;
            }
            continue;
        }
        // Block comment (nestable)
        if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < s.len() {
                if s[i] == '/' && s.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if s[i] == '*' && s.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    out.push(blank(s[i]));
                    i += 1;
                }
            }
            continue;
        }
        // Raw strings: r"..", r#".."#, br"..", cr".."
        if c == 'r' {
            let prev = if i > 0 { Some(s[i - 1]) } else { None };
            let prev2 = if i > 1 { Some(s[i - 2]) } else { None };
            let prefix_ok = match prev {
                None => true,
                Some('b' | 'c') => !prev2.is_some_and(is_ident),
                Some(p) => !is_ident(p),
            };
            let mut j = i + 1;
            while j < s.len() && s[j] == '#' {
                j += 1;
            }
            if prefix_ok && j < s.len() && s[j] == '"' {
                let hashes = j - i - 1;
                out.extend(&s[i..=j]);
                i = j + 1;
                let ends =
                    |i: usize| s[i] == '"' && (0..hashes).all(|h| s.get(i + 1 + h) == Some(&'#'));
                let end = (i..s.len()).find(|&i| ends(i)).unwrap_or(s.len());
                literal(&out, s[i..end].iter().collect());
                while i < s.len() {
                    if i == end {
                        out.push('"');
                        for _ in 0..hashes {
                            out.push('#');
                        }
                        i += 1 + hashes;
                        break;
                    }
                    out.push(blank(s[i]));
                    i += 1;
                }
                continue;
            }
        }
        // Normal strings
        if c == '"' {
            out.push('"');
            i += 1;
            literal(&out, unescape(&s[i..]));
            while i < s.len() {
                if s[i] == '\\' {
                    out.push(' ');
                    if let Some(&e) = s.get(i + 1) {
                        out.push(blank(e));
                    }
                    i += 2;
                    continue;
                }
                if s[i] == '"' {
                    out.push('"');
                    i += 1;
                    break;
                }
                out.push(blank(s[i]));
                i += 1;
            }
            continue;
        }
        // Char literals vs lifetimes
        if c == '\'' {
            if next == Some('\\') {
                // '\n', '\x7f', '\u{1F980}'
                let mut j = i + 3;
                while j < s.len() && s[j] != '\'' && j - i < 12 {
                    j += 1;
                }
                if s.get(j) == Some(&'\'') {
                    for _ in i..=j {
                        out.push(' ');
                    }
                    i = j + 1;
                    continue;
                }
            } else if s.get(i + 2) == Some(&'\'') {
                out.push_str("   ");
                i += 3;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    (out, literals)
}

/// The value of the string literal whose text starts here, up to its closing quote.
fn unescape(s: &[char]) -> String {
    let mut out = String::new();
    let mut rest = s.iter().copied().peekable();
    while let Some(c) = rest.next() {
        if c == '"' {
            break;
        }
        if c != '\\' {
            out.push(c);
            continue;
        }
        let code = |digits: String| {
            u32::from_str_radix(&digits, 16)
                .ok()
                .and_then(char::from_u32)
        };
        match rest.next() {
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some('r') => out.push('\r'),
            Some('0') => out.push('\0'),
            Some('x') => out.extend(code(rest.by_ref().take(2).collect())),
            Some('u') => {
                let digits = rest.by_ref().skip(1).take_while(|c| *c != '}');
                out.extend(code(digits.filter(|c| *c != '_').collect()));
            }
            // A line that ends in `\` goes on at the first word of the next one.
            Some('\n' | '\r') => while rest.next_if(|c| c.is_whitespace()).is_some() {},
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// Whether the text has a word that starts an item, whose generics and `where` clauses have commas
/// of their own.
fn starts_an_item(text: &str) -> bool {
    const WORDS: [&str; 14] = [
        "const",
        "enum",
        "extern",
        "fn",
        "impl",
        "let",
        "macro_rules",
        "mod",
        "static",
        "struct",
        "trait",
        "type",
        "union",
        "use",
    ];
    text.split(|c| !is_ident(c))
        .any(|word| WORDS.contains(&word))
}

/// End (exclusive) of what starts at `from`: its closing brace, or the `;` if it has no body. A
/// field, a match arm or a parameter ends at its comma, or where the list around it does.
pub(super) fn item_end(code: &str, from: usize) -> usize {
    let (mut nesting, mut braces) = (0usize, 0usize);
    for (i, b) in code.bytes().enumerate().skip(from) {
        let top = nesting == 0 && braces == 0;
        match b {
            b')' | b']' | b'}' if top => return i,
            b'(' | b'[' => nesting += 1,
            b')' | b']' => nesting = nesting.saturating_sub(1),
            b'{' => braces += 1,
            b'}' => {
                braces = braces.saturating_sub(1);
                // Braces inside parentheses belong to an argument: `#[case(Foo { a: 1 })]`.
                if braces == 0 && nesting == 0 {
                    return i + 1;
                }
            }
            b';' if top => return i + 1,
            b',' if top && !starts_an_item(&code[from..i]) => return i + 1,
            _ => {}
        }
    }
    code.len()
}

/// End (exclusive) of the parameter list whose `(` is just before `from`.
fn params_end(code: &[u8], from: usize) -> usize {
    let mut open = 1usize;
    for (i, b) in code.iter().enumerate().skip(from) {
        match b {
            b'(' => open += 1,
            b')' => open -= 1,
            _ => {}
        }
        if open == 0 {
            return i + 1;
        }
    }
    code.len()
}

/// Line numbers covered by `extern` items, `no_mangle` functions and `extern` function pointer
/// types. A type covers only itself: a function that takes a C callback is not an FFI function.
pub(super) fn ffi_lines(code: &str) -> HashSet<usize> {
    // Newline offsets once, then a binary search per match: counting newlines from the start
    // for every match is quadratic on files with thousands of `no_mangle` functions.
    let newlines: Vec<usize> = code
        .bytes()
        .enumerate()
        .filter_map(|(i, b)| (b == b'\n').then_some(i))
        .collect();
    let line_of = |at: usize| newlines.partition_point(|&n| n < at);
    let mut lines = HashSet::new();
    for c in RE_FFI.captures_iter(code) {
        let Some(m) = c.get(0) else { continue };
        let end = if c.get(1).is_some() {
            params_end(code.as_bytes(), m.end())
        } else {
            // From after the attribute: its `]` closes nothing that `item_end` has seen open.
            let attr = m.as_str() == "no_mangle";
            let from = if attr {
                code[m.end()..].find(']')
            } else {
                None
            };
            item_end(code, from.map_or(m.start(), |at| m.end() + at + 1))
        };
        lines.extend(line_of(m.start())..=line_of(end.saturating_sub(1)));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_lines_cover_each_item() {
        let code = "fn a() {}\n#[no_mangle]\npub extern \"C\" fn b() {\n    1;\n}\nfn c() {}\n";
        let mut lines: Vec<usize> = ffi_lines(code).into_iter().collect();
        lines.sort();
        assert_eq!(lines, [1, 2, 3, 4]);
    }

    #[test]
    fn many_ffi_functions_stay_fast() {
        let code = "#[no_mangle]\npub extern \"C\" fn f() { 1; }\n".repeat(10_000);
        let start = std::time::Instant::now();
        assert_eq!(ffi_lines(&code).len(), 20_000);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(2),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn literals_have_their_value_and_their_line() {
        let src = "f(\"a\\n\\\"b\\\"\\x41\\u{1F9_80}\");\n// \"no\"\nlet c = '\"';\ng(r#\"raw \\n \"x\" \n end\"#, b\"two \\\n    lines\");\nh(\"\", \"é\");\n";
        let (code, literals) = strip(src);
        let found: Vec<(usize, &str)> =
            literals.iter().map(|l| (l.line, l.text.as_str())).collect();
        assert_eq!(
            found,
            [
                (1, "a\n\"b\"A\u{1F980}"),
                (4, "raw \\n \"x\" \n end"),
                (5, "two lines"),
                (7, ""),
                (7, "é")
            ]
        );
        assert!(literals.iter().all(|l| code[l.at..].starts_with('"')));
    }

    #[test]
    fn strips_comments_and_literals() {
        let src = "let a = \"unsafe { }\"; // unsafe\n/* unsafe /* nested */ unsafe */ let c = '\"'; let r = r#\"unsafe\"#; fn f<'a>(x: &'a str) {}";
        let out = strip_comments_and_strings(src);
        assert!(!out.contains("unsafe"), "{out}");
        assert!(out.contains("fn f<'a>(x: &'a str)"), "{out}");
        assert_eq!(out.lines().count(), src.lines().count());
    }
}
