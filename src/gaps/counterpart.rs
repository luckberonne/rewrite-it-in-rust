//! How long each function of the original is, by name, to tell a port that does the work from one
//! that only has the name. Languages are read by shape, not parsed: the sizes are a hint, and what
//! they find is listed to be read, never trusted.

use super::items;
use super::lex::{Source, close_of};
use regex::Regex;
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

static PY_DEF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(\s*)(?:async\s+)?def\s+(\w+)\s*\(").expect("a fixed pattern"));
static HEADS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
    [
        r"\bfunction\s*\*?\s*(\w+)\s*\(",
        r"\bfunc\s+(?:\([^)]*\)\s*)?(\w+)\s*\(",
        r"(?:const|let|var)\s+(\w+)\s*=\s*(?:async\s*)?(?:\([^()]*\)|\w+)\s*(?::[^=;]+)?=>\s*\{",
        r"\b(\w+)\s*\([^(){};]*\)\s*(?:const\s*)?(?::\s*[\w<>\[\]|. ]+)?\s*\{",
    ]
    .iter()
    .map(|p| Regex::new(p).expect("a fixed pattern"))
    .collect()
});
const NOT_FUNCTIONS: &[&str] = &[
    "if", "for", "while", "switch", "catch", "function", "return", "else", "sizeof", "do", "with",
    "match", "elif", "typeof",
];

/// The name as a port would write it: `parseLine` and `parse_line` are the same.
pub(super) fn normal(name: &str) -> String {
    let mut out = String::new();
    let mut last = ' ';
    for c in name.trim_start_matches('_').chars() {
        if c.is_uppercase() && (last.is_lowercase() || last.is_ascii_digit()) {
            out.push('_');
        }
        out.extend(c.to_lowercase());
        last = c;
    }
    out
}

/// Lines that do something: not blank, not a lone brace.
pub(super) fn work_lines(code: &str) -> usize {
    code.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.chars().all(|c| "{}();,".contains(c)) && !padding(l))
        .count()
}

/// `let _a = 1;` or `let _d = _a + _b;`: a line that is there to be counted. A call is not padding:
/// `let _guard = lock();` does something.
fn padding(line: &str) -> bool {
    static PAD: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"^let\s+_\w*\s*(?::[^=]+)?=\s*[\w.\x22 +*/%&|^<>!-]*\s*;$")
            .expect("a fixed pattern")
    });
    PAD.is_match(line)
}

/// What the original has by function name: the shortest body of that name.
#[derive(Default)]
pub struct Originals {
    sizes: HashMap<String, usize>,
}

impl Originals {
    fn add(&mut self, name: &str, lines: usize) {
        let e = self.sizes.entry(normal(name)).or_insert(lines);
        *e = (*e).min(lines);
    }

    /// Lines of work of the original's function that the Rust one `name` stands for.
    pub fn lines_of(&self, name: &str) -> Option<usize> {
        self.sizes.get(&normal(name)).copied()
    }

    pub fn is_empty(&self) -> bool {
        self.sizes.is_empty()
    }

    /// Read the file or the folder.
    pub fn read(path: &Path) -> Self {
        let mut me = Originals::default();
        let mut walk = ignore::WalkBuilder::new(path);
        walk.standard_filters(false)
            .hidden(true)
            .filter_entry(|e| !matches!(e.file_name().to_str(), Some("target" | "node_modules")));
        for entry in walk.build().filter_map(Result::ok) {
            let ext = entry.path().extension().and_then(|e| e.to_str());
            let Some(ext) = ext else { continue };
            let Ok(text) = std::fs::read_to_string(entry.path()) else {
                continue;
            };
            match ext {
                "py" => me.python(&text),
                "rs" => me.rust(&text),
                "js" | "mjs" | "cjs" | "ts" | "tsx" | "jsx" | "c" | "h" | "cc" | "cpp" | "hpp"
                | "go" | "java" => me.braces(&text),
                _ => {}
            }
        }
        me
    }

    fn rust(&mut self, text: &str) {
        let src = Source::new(text);
        for f in items::parse(&src).funcs {
            if let Some((open, end)) = f.body {
                self.add(
                    &f.name,
                    work_lines(&src.slice(&src.code, open + 1, end - 1)),
                );
            }
        }
    }

    fn braces(&mut self, text: &str) {
        let src = Source::new(text);
        let code: String = src.code.iter().collect();
        for head in HEADS.iter() {
            for m in head.captures_iter(&code) {
                let (Some(whole), Some(name)) = (m.get(0), m.get(1)) else {
                    continue;
                };
                if NOT_FUNCTIONS.contains(&name.as_str()) {
                    continue;
                }
                let at = code[..whole.end()].chars().count();
                let open = if whole.as_str().ends_with('{') {
                    at - 1
                } else {
                    let paren = at - 1;
                    let after = close_of(&src.code, paren);
                    match (after..src.code.len()).find(|&i| matches!(src.code[i], '{' | ';')) {
                        Some(i) if src.code[i] == '{' => i,
                        _ => continue,
                    }
                };
                let end = close_of(&src.code, open);
                self.add(
                    name.as_str(),
                    work_lines(&src.slice(&src.code, open + 1, end - 1)),
                );
            }
        }
    }

    pub(super) fn python(&mut self, text: &str) {
        let lines: Vec<&str> = text.lines().collect();
        for (n, line) in lines.iter().enumerate() {
            let Some(m) = PY_DEF.captures(line) else {
                continue;
            };
            let indent = m[1].len();
            let (mut depth, mut i) = (0i32, n);
            // The header may take several lines: it ends at the `:` outside brackets.
            loop {
                let l = lines.get(i).copied().unwrap_or("");
                depth +=
                    l.matches(['(', '[']).count() as i32 - l.matches([')', ']']).count() as i32;
                if depth <= 0 || i + 1 >= lines.len() {
                    break;
                }
                i += 1;
            }
            let mut body = 0;
            let mut in_doc = false;
            for l in &lines[(i + 1).min(lines.len())..] {
                let t = l.trim();
                if t.is_empty() {
                    continue;
                }
                if l.len() - l.trim_start().len() <= indent && !in_doc {
                    break;
                }
                let quotes = t.matches("\"\"\"").count() + t.matches("'''").count();
                let was = in_doc;
                if quotes % 2 == 1 {
                    in_doc = !in_doc;
                }
                if !(was || quotes > 0 || t.starts_with('#')) {
                    body += 1;
                }
            }
            self.add(&m[2], body);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_match_across_cases() {
        assert_eq!(normal("parseLine"), normal("parse_line"));
        assert_eq!(normal("_private_helper"), "private_helper");
    }

    #[test]
    fn sizes_of_python_and_c_like_functions() {
        let mut o = Originals::default();
        o.python("def top(a,\n        b):\n    \"\"\"Doc\n    more\"\"\"\n    x = 1\n    # note\n\n    return x\n\nz = 2\n");
        assert_eq!(o.lines_of("top"), Some(2));
        o.braces("static int jsmn_fill(a, b) {\n  if (a) {\n    return 1;\n  }\n  return 0;\n}\nconst go = (x) => {\n  run(x);\n};\nfunction named(x) { if (x) { return 1; } }\n");
        assert_eq!(o.lines_of("jsmn_fill"), Some(3));
        assert_eq!(o.lines_of("go"), Some(1));
        assert_eq!(o.lines_of("named"), Some(1));
    }
}
