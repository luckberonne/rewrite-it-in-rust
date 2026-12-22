//! Ruby source without what only looks like code: comments, strings, here-documents.

use regex::Regex;
use std::sync::LazyLock;

/// `<<~SQL`, `<<-'EOS'`, `<<EOS`; but not `a << B`.
static HEREDOC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<<([~-]?)(["'`]?)([A-Z_][A-Za-z0-9_]*)"#).unwrap());

pub(super) struct Line {
    /// How far it is indented.
    pub indent: usize,
    /// The line without its comment.
    pub code: String,
    /// The same with empty strings, except for the code in `#{…}`.
    pub bare: String,
}

pub(super) fn lines(src: &str) -> Vec<Line> {
    let mut out = Vec::new();
    let mut in_comment = false;
    // The words that end the here-documents that are open.
    let mut waiting: Vec<String> = Vec::new();
    for line in src.lines() {
        if let Some(end) = waiting.first() {
            if line.trim() == end {
                waiting.remove(0);
            }
            continue;
        }
        if line.starts_with("=begin") || line.starts_with("=end") {
            in_comment = line.starts_with("=begin");
            continue;
        }
        if line.trim_end() == "__END__" {
            break;
        }
        if in_comment || line.trim().is_empty() {
            continue;
        }
        let (code, bare) = split(line);
        waiting.extend(HEREDOC.captures_iter(&code).map(|c| c[3].to_string()));
        out.push(Line {
            indent: line.len() - line.trim_start().len(),
            code,
            bare,
        });
    }
    out
}

/// The line without its comment, with and without what its strings say.
fn split(line: &str) -> (String, String) {
    let mut bare = String::with_capacity(line.len());
    let mut at = 0;
    while let Some(c) = line[at..].chars().next() {
        let rest = &line[at + c.len_utf8()..];
        match c {
            '#' => break,
            // Without its end on this line it is an apostrophe in a regex, not a string.
            '"' | '\'' | '`' => {
                if let Some(len) = string_len(rest, c) {
                    bare.push(c);
                    if c != '\'' {
                        interpolated(&rest[..len], &mut bare);
                    }
                    bare.push(c);
                    at += len + 2;
                    continue;
                }
            }
            // `%w[Foo Bar]` is a list of strings.
            '%' if rest.starts_with(['w', 'i', 'W', 'I']) => {
                let close = match rest[1..].chars().next() {
                    Some('[') => ']',
                    Some('(') => ')',
                    Some('{') => '}',
                    _ => '\0',
                };
                if let Some(end) = rest.find(close) {
                    at += end + 2;
                    continue;
                }
            }
            _ => {}
        }
        bare.push(c);
        at += c.len_utf8();
    }
    (line[..at].to_string(), bare)
}

/// Bytes up to the quote that closes the string.
fn string_len(rest: &str, quote: char) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in rest.char_indices() {
        if c == quote && !escaped {
            return Some(i);
        }
        escaped = c == '\\' && !escaped;
    }
    None
}

/// Copies the code of each `#{…}`.
fn interpolated(text: &str, out: &mut String) {
    for part in text.split("#{").skip(1) {
        out.push(' ');
        out.push_str(part.split('}').next().unwrap_or(""));
        out.push(' ');
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_code() {
        let src = "a = \"Foo #{Bar.x} 'q'\" # Baz\n=begin\nFoo\n=end\nsql = <<~SQL\n  SELECT Foo\nSQL\nb << C\n%w[D E].f\ndon't\n__END__\nZ\n";
        let bare: Vec<String> = lines(src).into_iter().map(|l| l.bare).collect();
        assert_eq!(
            bare,
            ["a = \" Bar.x \" ", "sql = <<~SQL", "b << C", ".f", "don't"]
        );
        assert_eq!(lines("x 'a#b' # c\n")[0].code, "x 'a#b' ");
    }
}
