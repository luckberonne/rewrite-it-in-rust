//! Lines of code: neither blank nor only comments.

use crate::lang::Lang;

/// Count lines that are neither blank nor only comments.
pub fn count_code(lang: Lang, content: &str) -> usize {
    let prefixes = lang.comment_prefixes();
    if prefixes.contains(&"/*") {
        let backtick_strings = matches!(lang, Lang::Go | Lang::JavaScript | Lang::TypeScript);
        return count_c_like(content, backtick_strings);
    }
    content
        .lines()
        .filter(|line| {
            let t = line.trim();
            !t.is_empty()
                && !prefixes
                    .iter()
                    .any(|p| t.starts_with(p) && (*p != "*" || t == "*"))
        })
        .count()
}

/// `//` and `/* */`: a line counts when something other than a comment is left on it. Strings are
/// skipped, so a `"src/*"` does not open a comment.
fn count_c_like(content: &str, backtick_strings: bool) -> usize {
    let mut count = 0;
    let mut in_block = false;
    // Lines inside a block that is still open: code after all if it never closes, which means
    // what looked like `/*` was something else.
    let mut pending = 0;
    // What closes the multi-line string we are in.
    let mut string_end: Option<&str> = None;
    for line in content.lines() {
        let mut rest = line.trim();
        if rest.is_empty() {
            continue;
        }
        let was_in_block = in_block;
        let mut code = false;
        while !rest.is_empty() {
            if in_block {
                let Some(end) = rest.find("*/") else { break };
                in_block = false;
                pending = 0;
                rest = &rest[end + 2..];
            } else if let Some(end) = string_end {
                code = true;
                let Some(at) = rest.find(end) else { break };
                string_end = None;
                rest = &rest[at + end.len()..];
            } else if rest.starts_with("//") {
                break;
            } else if let Some(after) = rest.strip_prefix("/*") {
                in_block = true;
                rest = after;
            } else if let Some(after) = rest.strip_prefix("\"\"\"") {
                code = true;
                string_end = Some("\"\"\"");
                rest = after;
            } else {
                let mut chars = rest.chars();
                let c = chars.next().unwrap_or_default();
                code |= !c.is_whitespace();
                match c {
                    // `/\/*$/`: an escape outside a string is a regex literal's.
                    '\\' => {
                        chars.next();
                    }
                    '"' | '\'' | '`' => match closing_quote(chars.as_str(), c) {
                        Some(at) => chars = chars.as_str()[at + 1..].chars(),
                        None if c == '`' && backtick_strings => string_end = Some("`"),
                        // A lifetime, a digit separator or an apostrophe: not a string.
                        None => {}
                    },
                    _ => {}
                }
                rest = chars.as_str();
            }
        }
        if code {
            count += 1;
        } else if was_in_block && in_block {
            pending += 1;
        }
    }
    count + if in_block { pending } else { 0 }
}

/// Where the next unescaped `quote` is.
fn closing_quote(s: &str, quote: char) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if c == quote && !escaped {
            return Some(i);
        }
        escaped = c == '\\' && !escaped;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_code_lines() {
        let c =
            "// header\n#include <stdio.h>\n\n/* block\n * more\n */\nint main() {\n  *p = 1;\n}\n";
        assert_eq!(count_code(Lang::C, c), 4);
        let py = "# comment\nimport os\n\nx = 1  # trailing\n";
        assert_eq!(count_code(Lang::Python, py), 2);
    }

    #[test]
    fn block_comments_are_not_code() {
        let c =
            "/*\n  no leading stars\n\n*/\nint a; /* tail\n more */\n/* x */ int b;\n  * p = 1;\n";
        assert_eq!(count_code(Lang::C, c), 3);
        // Comment markers inside strings, chars and regex literals are not comments.
        let js =
            "const a = \"src/*\";\nconst b = '//x /*';\ns.replace(/\\/*$/, \"\");\nconst c = 1;\n";
        assert_eq!(count_code(Lang::JavaScript, js), 4);
        let template = "const q = `\n  src/*\n`;\n/* real\n*/\nrun(q);\n";
        assert_eq!(count_code(Lang::TypeScript, template), 4);
        let java = "String s = \"\"\"\n  a/*\n  \"\"\";\n/* c */\n";
        assert_eq!(count_code(Lang::Java, java), 3);
        let rust = "fn f<'a>(x: &'a str) {} /*\n*/\nlet y = 1;\n";
        assert_eq!(count_code(Lang::Rust, rust), 2);
        // A block that never closes was not a comment.
        assert_eq!(count_code(Lang::C, "x();\nglob(src/*);\ny();\nz();\n"), 4);
    }
}
