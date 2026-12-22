//! What each part of a source file is: code, or a comment, a string or a regular expression.
//!
//! A port says the same things as its original: usage texts, messages, licences, SQL. It never
//! needs the original's code. The difference is where the text was in the original.

use crate::lang::Lang;
use std::path::Path;

/// How a language writes what is not code.
struct Syntax {
    line: &'static [&'static str],
    block: &'static [(&'static str, &'static str)],
    /// Quotes that end on their line, however they are closed.
    quotes: &'static [&'static str],
    /// Quotes that can span lines, longest first.
    long: &'static [(&'static str, &'static str)],
    /// `/…/` is a regular expression.
    regexes: bool,
    /// `<<EOF … EOF` is a string.
    heredocs: bool,
}

const C_BLOCK: &[(&str, &str)] = &[("/*", "*/")];

fn syntax(lang: Lang) -> Syntax {
    let base = Syntax {
        line: &["//"],
        block: C_BLOCK,
        quotes: &["\"", "'"],
        long: &[],
        regexes: false,
        heredocs: false,
    };
    let hash = Syntax {
        line: &["#"],
        block: &[],
        ..base
    };
    match lang {
        Lang::C | Lang::Cpp | Lang::ObjectiveC | Lang::Zig => base,
        Lang::Go => Syntax {
            long: &[("`", "`")],
            ..base
        },
        Lang::JavaScript | Lang::TypeScript => Syntax {
            long: &[("`", "`")],
            regexes: true,
            ..base
        },
        Lang::Java | Lang::Kotlin | Lang::Scala | Lang::Swift | Lang::CSharp => Syntax {
            long: &[("\"\"\"", "\"\"\"")],
            ..base
        },
        Lang::Dart | Lang::Groovy => Syntax {
            long: &[("\"\"\"", "\"\"\""), ("'''", "'''")],
            ..base
        },
        Lang::Php => Syntax {
            line: &["//", "#"],
            quotes: &[],
            long: &[("\"", "\""), ("'", "'")],
            heredocs: true,
            ..base
        },
        Lang::Rust => Syntax {
            quotes: &[],
            long: &[("\"", "\"")],
            ..base
        },
        Lang::Python | Lang::Elixir | Lang::Julia | Lang::Nim => Syntax {
            long: &[("\"\"\"", "\"\"\""), ("'''", "'''")],
            ..hash
        },
        Lang::R => hash,
        // Only double quotes make a string: an apostrophe is text, and braces hold code.
        Lang::Tcl => Syntax {
            quotes: &[],
            long: &[("\"", "\"")],
            ..hash
        },
        Lang::Ruby | Lang::Crystal => Syntax {
            block: &[("\n=begin", "\n=end")],
            quotes: &[],
            long: &[("\"", "\""), ("'", "'")],
            regexes: true,
            heredocs: true,
            ..hash
        },
        Lang::Perl => Syntax {
            block: &[("\n=", "\n=cut")],
            quotes: &[],
            long: &[("\"", "\""), ("'", "'")],
            regexes: true,
            heredocs: true,
            ..hash
        },
        Lang::Shell => Syntax {
            quotes: &[],
            long: &[("\"", "\""), ("'", "'")],
            heredocs: true,
            ..hash
        },
        Lang::Lua => Syntax {
            line: &["--"],
            block: &[("--[[", "]]")],
            long: &[("[[", "]]")],
            ..base
        },
        Lang::Haskell => Syntax {
            line: &["--"],
            block: &[("{-", "-}")],
            quotes: &["\""],
            ..base
        },
        Lang::Erlang => Syntax {
            line: &["%"],
            block: &[],
            quotes: &["\""],
            ..base
        },
        Lang::Clojure => Syntax {
            line: &[";"],
            block: &[],
            quotes: &[],
            long: &[("\"", "\"")],
            ..base
        },
        Lang::OCaml | Lang::FSharp => Syntax {
            line: if matches!(lang, Lang::FSharp) {
                &["//"]
            } else {
                &[]
            },
            block: &[("(*", "*)")],
            quotes: &[],
            long: &[("\"", "\"")],
            ..base
        },
        Lang::Pascal => Syntax {
            block: &[("{", "}"), ("(*", "*)")],
            quotes: &["'"],
            ..base
        },
        Lang::VisualBasic => Syntax {
            line: &["'"],
            block: &[],
            quotes: &["\""],
            ..base
        },
        Lang::Fortran => Syntax {
            line: &["!"],
            block: &[],
            ..base
        },
        Lang::Cobol => Syntax {
            line: &["*>"],
            block: &[],
            ..base
        },
    }
}

/// The language of a file, also for the build output (`x.min.js`) and the scripts without an
/// extension that `Lang::from_path` leaves out.
pub(super) fn language(path: &Path, text: &[u8]) -> Option<Lang> {
    if let Some(lang) = Lang::from_path(path) {
        return Some(lang);
    }
    let extension = path.extension().and_then(|e| e.to_str());
    match extension {
        Some("js") => return Some(Lang::JavaScript),
        Some("ts") => return Some(Lang::TypeScript),
        Some("awk") => return Some(Lang::Shell),
        _ => {}
    }
    let first = text.split(|b| *b == b'\n').next().unwrap_or(&[]);
    let program = std::str::from_utf8(first).ok()?.strip_prefix("#!")?;
    let program = program
        .split(['/', ' '])
        .rfind(|w| !w.is_empty() && !w.starts_with('-'))?;
    [
        ("python", Lang::Python),
        ("ruby", Lang::Ruby),
        ("perl", Lang::Perl),
        ("node", Lang::JavaScript),
        ("php", Lang::Php),
        ("lua", Lang::Lua),
        ("sh", Lang::Shell),
    ]
    .into_iter()
    .find_map(|(name, lang)| program.contains(name).then_some(lang))
}

/// For each byte of a source file, whether it is code. An approximation: it follows quotes and
/// comments, not the grammar.
pub(super) fn code_bytes(lang: Lang, text: &[u8]) -> Vec<bool> {
    let syntax = syntax(lang);
    let mut code = vec![true; text.len()];
    let mut i = 0;
    while i < text.len() {
        let end = other_end(&syntax, text, i);
        match end {
            Some(end) => {
                code[i..end].fill(false);
                i = end.max(i + 1);
            }
            // An escaped quote opens nothing: `\'` in a shell.
            None if text[i] == b'\\' => i += 2,
            None => i += 1,
        }
    }
    code
}

/// If a comment, a string or a regular expression starts at `at`, where it ends.
fn other_end(s: &Syntax, text: &[u8], at: usize) -> Option<usize> {
    let rest = &text[at..];
    let line_end = || find(rest, b"\n").map_or(text.len(), |n| at + n);
    for (open, close) in s.block {
        if rest.starts_with(open.as_bytes()) {
            let from = at + open.len();
            return Some(
                find(&text[from..], close.as_bytes()).map_or(text.len(), |n| {
                    // Leave the newline of `\n=cut` to start the next line.
                    from + n + close.len()
                }),
            );
        }
    }
    if s.line.iter().any(|c| rest.starts_with(c.as_bytes())) {
        // `$#`, `${x#y}` and `a#b` are not comments.
        let before = at.checked_sub(1).map(|b| text[b]);
        if rest[0] != b'#'
            || before.is_none_or(|b| b.is_ascii_whitespace() || b";(){}[],".contains(&b))
        {
            return Some(line_end());
        }
    }
    if s.heredocs
        && let Some(end) = heredoc_end(text, at)
    {
        return Some(end);
    }
    for (open, close) in s.long {
        if rest.starts_with(open.as_bytes()) {
            return Some(quote_end(text, at + open.len(), close.as_bytes(), false));
        }
    }
    for quote in s.quotes {
        if rest.starts_with(quote.as_bytes()) {
            return Some(quote_end(text, at + 1, quote.as_bytes(), true));
        }
    }
    if s.regexes && rest[0] == b'/' && regex_can_start(&text[..at]) {
        return Some(quote_end(text, at + 1, b"/", true));
    }
    None
}

/// The end (exclusive) of a string whose first byte is at `from`.
fn quote_end(text: &[u8], from: usize, close: &[u8], one_line: bool) -> usize {
    let mut i = from;
    while i < text.len() {
        if text[i] == b'\\' {
            i += 2;
        } else if text[i..].starts_with(close) {
            return i + close.len();
        } else if one_line && text[i] == b'\n' {
            return i;
        } else {
            i += 1;
        }
    }
    text.len()
}

/// Whether a `/` after this text starts a regular expression instead of dividing.
fn regex_can_start(before: &[u8]) -> bool {
    let before = before.trim_ascii_end();
    let Some(last) = before.last() else {
        return true;
    };
    b"(,=:[!&|?{};~".contains(last)
        || [&b"return"[..], b"typeof", b"if", b"unless", b"and", b"or"]
            .iter()
            .any(|word| before.ends_with(word))
}

/// The end of a here-document that starts at `at` (`<<EOF`, `<<-'EOF'`, `<<~EOF`, `<<<EOF`).
fn heredoc_end(text: &[u8], at: usize) -> Option<usize> {
    let rest = text[at..].strip_prefix(b"<<")?;
    let rest = rest.strip_prefix(b"<").unwrap_or(rest);
    let word = rest
        .iter()
        .skip_while(|b| b"-~'\" \\".contains(b))
        .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_');
    let word: Vec<u8> = word.copied().collect();
    if !word.first()?.is_ascii_alphabetic() {
        return None;
    }
    let mut start = at + find(&text[at..], b"\n")? + 1;
    while start < text.len() {
        let end = find(&text[start..], b"\n").map_or(text.len(), |n| start + n);
        let line = text[start..end].trim_ascii();
        if line.strip_suffix(b";").unwrap_or(line) == word {
            return Some(end);
        }
        start = end + 1;
    }
    None
}

fn find(text: &[u8], what: &[u8]) -> Option<usize> {
    let first = *what.first()?;
    let mut from = 0;
    while let Some(n) = text[from..].iter().position(|b| *b == first) {
        if text[from + n..].starts_with(what) {
            return Some(from + n);
        }
        from += n + 1;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The code of `text`, with everything else as dots.
    fn code(lang: Lang, text: &str) -> String {
        let is_code = code_bytes(lang, text.as_bytes());
        let kept = text.bytes().zip(is_code);
        let kept = kept.map(|(b, code)| if code || b == b'\n' { b } else { b'.' });
        String::from_utf8(kept.collect()).unwrap()
    }

    #[test]
    fn strings_and_comments_are_not_code() {
        for (lang, text, expected) in [
            (
                Lang::C,
                "f(\"a\\\"b\", '\"'); /* x\ny */ g(); // z\nh();",
                "f(......, ...); ....\n.... g(); ....\nh();",
            ),
            (
                Lang::Python,
                "def f():\n  \"\"\"doc 'x\n  \"\"\"\n  return 'a' # it's\nx = y[1]",
                "def f():\n  .........\n.....\n  return ... ......\nx = y[1]",
            ),
            (
                Lang::JavaScript,
                "a = b / c / d; r = /[\"']+/g; s = `x\n${y}`; t(/`/)",
                "a = b / c / d; r = .......g; s = ..\n.....; t(...)",
            ),
            (
                Lang::Shell,
                "n=$#; f=${x#y} # it's\ncat <<'EOF' >&2\nusage: $0\nEOF\necho \\' ok",
                "n=$#; f=${x#y} ......\ncat ...........\n.........\n...\necho \\' ok",
            ),
            (
                Lang::Ruby,
                "x = <<~TXT\n  hi\n  TXT\ny << z\n=begin\nold\n=end\nputs 1",
                "x = ......\n....\n.....\ny << z\n......\n...\n....\nputs 1",
            ),
            (
                Lang::Perl,
                "my $n = $#a;\n=head1 NAME\n\nx\n\n=cut\nprint $n if /'/;",
                "my $n = $#a;\n...........\n\n.\n\n....\nprint $n if ...;",
            ),
            (
                Lang::Lua,
                "--[[ a\nb ]] f([[x\ny]]) -- z",
                "......\n.... f(...\n...) ....",
            ),
            (Lang::Pascal, "x := 'it'; { no } y", "x := ....; ...... y"),
        ] {
            assert_eq!(code(lang, text), expected, "{lang:?}");
        }
    }

    #[test]
    fn unclosed_text_does_not_overrun() {
        for lang in Lang::ALL {
            for text in [
                "\"", "'", "/*", "\\", "<<EOF", "<<", "=", "/", "{-", "`", "#", "",
            ] {
                assert_eq!(code_bytes(lang, text.as_bytes()).len(), text.len());
            }
        }
        // A quote that never closes loses one line, not the file.
        assert_eq!(code(Lang::C, "#error don't\nx();"), "#error don..\nx();");
    }

    #[test]
    fn recognises_scripts_and_minified_code() {
        let lang = |path: &str, text: &str| language(Path::new(path), text.as_bytes());
        assert_eq!(lang("a/app.min.js", ""), Some(Lang::JavaScript));
        assert_eq!(lang("z", "#!/usr/bin/env python3\n"), Some(Lang::Python));
        assert_eq!(lang("z", "#!/bin/bash -e\n"), Some(Lang::Shell));
        assert_eq!(lang("z", "#!/usr/bin/env node\n"), Some(Lang::JavaScript));
        assert_eq!(lang("README.md", "# x"), None);
        assert_eq!(lang("LICENSE", "MIT"), None);
        assert_eq!(lang("data.bin", "#!"), None);
    }
}
