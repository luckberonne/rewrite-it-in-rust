//! What a file imports, by the module it names and not by the text of the line: quotes, comments,
//! docstrings, wrapping and relative forms make no difference.

use regex::Regex;
use std::sync::LazyLock;

fn kind(path: &str) -> &str {
    path.rsplit_once('.').map_or("", |(_, end)| end)
}

fn hash_comments(path: &str) -> bool {
    matches!(kind(path), "py" | "pyw" | "pl" | "pm" | "rb" | "sh")
        || path.ends_with("Makefile")
        || matches!(kind(path), "mk" | "cmake" | "toml" | "cfg")
        || path.ends_with("CMakeLists.txt")
}

/// The code without its comments and, in Python, its docstrings. Strings stay.
pub(crate) fn code(text: &[u8], path: &str) -> String {
    let s: Vec<char> = String::from_utf8_lossy(text).chars().collect();
    let hash = hash_comments(path);
    let python = matches!(kind(path), "py" | "pyw");
    let script = matches!(kind(path), "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs");
    let mut out = String::new();
    let mut i = 0;
    let starts = |i: usize, t: &str| t.chars().enumerate().all(|(n, c)| s.get(i + n) == Some(&c));
    while i < s.len() {
        let c = s[i];
        if (hash && c == '#') || (!hash && starts(i, "//")) {
            while i < s.len() && s[i] != '\n' {
                i += 1;
            }
            continue;
        }
        if !hash && starts(i, "/*") {
            i += 2;
            while i < s.len() && !starts(i, "*/") {
                i += 1;
            }
            i += 2;
            out.push(' ');
            continue;
        }
        // A regular expression of JavaScript may hold quotes and `/*`.
        let regex = script
            && c == '/'
            && out
                .trim_end()
                .chars()
                .last()
                .is_none_or(|p| "(,=:[!&|?{};+-*%<>~^".contains(p));
        if matches!(c, '"' | '\'' | '`') || regex {
            let triple = python && (starts(i, "\"\"\"") || starts(i, "'''"));
            let width = if triple { 3 } else { 1 };
            let line = out.rsplit('\n').next().unwrap_or("");
            // A string that is a statement of its own says nothing to the program.
            let docstring = triple && line.trim().is_empty();
            let quote: String = std::iter::repeat_n(c, width).collect();
            let mut end = i + width;
            while end < s.len() && !starts(end, &quote) {
                if s[end] == '\\' {
                    end += 1;
                } else if s[end] == '\n' && !triple && c != '`' {
                    break;
                }
                end += 1;
            }
            let end = (end + width).min(s.len());
            if !docstring {
                out.extend(&s[i..end]);
            }
            i = end;
            continue;
        }
        out.push(c);
        i += 1;
    }
    out
}

fn regex(pattern: &str) -> Regex {
    Regex::new(pattern).expect("a fixed pattern")
}

static FROM: LazyLock<Regex> =
    LazyLock::new(|| regex(r"(?:^|[;:])\s*from\s+(\.*)([\w.]*)\s+import\b\s*\(?([\w\s,*.]*)"));
static IMPORT: LazyLock<Regex> = LazyLock::new(|| {
    regex(r"(?:^|[;:])\s*import\s+([\w.]+(?:\s+as\s+\w+)?(?:\s*,\s*[\w.]+(?:\s+as\s+\w+)?)*)")
});
static DYNAMIC: LazyLock<Regex> =
    LazyLock::new(|| regex(r#"(?:import_module|__import__)\(\s*['"](\.*)([\w.]+)['"]"#));
static SCRIPT: LazyLock<Regex> = LazyLock::new(|| {
    regex(r#"(?:\bfrom\s*|\brequire\s*\(\s*|\bimport\s*\(\s*|\bimport\s+)['"`]([^'"`\n]+)['"`]"#)
});
static INCLUDE: LazyLock<Regex> =
    LazyLock::new(|| regex(r#"(?m)^\s*#\s*include\s*["<]([^">\n]+)[">]"#));
static PERL: LazyLock<Regex> = LazyLock::new(|| regex(r"(?m)^\s*(?:use|require)\s+([A-Z][\w:]*)"));

/// `folder/.., rest` as one path, from the folder of `from`.
fn beside(from: &str, up: usize, rest: &str) -> String {
    let mut parts: Vec<&str> = from.split('/').collect();
    parts.pop();
    for _ in 0..up {
        parts.pop();
    }
    for part in rest.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

/// A module as a path without an ending: `a.b` of Python is `a/b`.
fn python(from: &str, dots: &str, name: &str) -> String {
    let name = name.replace('.', "/");
    match dots.len() {
        0 => name,
        n => beside(from, n - 1, &name),
    }
}

pub(crate) fn without_ending(path: &str) -> &str {
    for end in [
        ".py", ".js", ".jsx", ".ts", ".tsx", ".mjs", ".cjs", ".pm", ".pl",
    ] {
        if let Some(rest) = path.strip_suffix(end) {
            return rest;
        }
    }
    path
}

/// The modules and files that the code of `path` imports, as paths: `pkg/a`, `hex.h`.
pub(crate) fn targets(code: &str, path: &str) -> Vec<String> {
    let mut found = Vec::new();
    match kind(path) {
        "py" | "pyw" => {
            // One statement a line: what is in brackets or after a backslash goes on.
            let mut joined = String::new();
            let mut open = 0i32;
            for line in code.lines() {
                open += line.matches('(').count() as i32 - line.matches(')').count() as i32;
                joined.push_str(line.trim_end().trim_end_matches('\\'));
                joined.push(if open > 0 || line.ends_with('\\') {
                    ' '
                } else {
                    '\n'
                });
            }
            for line in joined.lines() {
                for c in FROM.captures_iter(line) {
                    let module = python(path, &c[1], &c[2]);
                    for one in c[3].split(',') {
                        if let Some(name) = one.split_whitespace().next().filter(|n| *n != "*") {
                            found.push(match module.is_empty() {
                                true => name.to_string(),
                                false => format!("{module}/{name}"),
                            });
                        }
                    }
                    found.push(module);
                }
                for c in IMPORT.captures_iter(line) {
                    for one in c[1].split(',') {
                        let module = one.split_whitespace().next().unwrap_or("");
                        let module = python(path, "", module);
                        // `import a.b.c` runs `a` and `a.b` too.
                        let mut at = module.as_str();
                        found.push(at.to_string());
                        while let Some((parent, _)) = at.rsplit_once('/') {
                            found.push(parent.to_string());
                            at = parent;
                        }
                    }
                }
            }
            for c in DYNAMIC.captures_iter(code) {
                found.push(python(path, &c[1], &c[2]));
            }
        }
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" => {
            for c in SCRIPT.captures_iter(code) {
                let spec = &c[1];
                found.push(if spec.starts_with('.') {
                    without_ending(&beside(path, 0, spec)).to_string()
                } else {
                    let spec = spec.trim_start_matches("@/").trim_start_matches("~/");
                    without_ending(spec).to_string()
                });
            }
        }
        "c" | "h" | "cc" | "cpp" | "cxx" | "hpp" | "hh" => {
            found.extend(INCLUDE.captures_iter(code).map(|c| beside("", 0, &c[1])));
        }
        "pl" | "pm" => {
            found.extend(PERL.captures_iter(code).map(|c| c[1].replace("::", "/")));
        }
        _ => {}
    }
    found.retain(|t| !t.is_empty());
    found
}

/// Does `target` name `file`?
pub(crate) fn names(target: &str, file: &str) -> bool {
    let ends =
        |path: &str| path == target || path.strip_suffix(target).is_some_and(|p| p.ends_with('/'));
    let stem = without_ending(file);
    ends(stem)
        || ["/__init__", "/index"]
            .iter()
            .any(|own| stem.strip_suffix(own).is_some_and(ends))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str, path: &str) -> Vec<String> {
        let mut found = targets(&code(text.as_bytes(), path), path);
        found.sort();
        found.dedup();
        found
    }

    #[test]
    fn the_same_import_however_it_is_written() {
        let plain = of("from pkg.a import f\n", "pkg/main.py");
        for text in [
            "from pkg.a import (\n    f,  # why\n)\n",
            "from pkg.a import f  # noqa\n",
            "from .a import f\n",
            "\"\"\"import pkg.other\"\"\"\nfrom pkg.a import \\\n    f\n",
        ] {
            assert_eq!(of(text, "pkg/main.py"), plain, "{text}");
        }
        let plain = of("import { g as h } from './b';\n", "js/app.js");
        assert_eq!(plain, ["js/b"]);
        assert_eq!(
            of(
                "import {\n  g as h,\n} from \"./b.js\"; // x\n",
                "js/app.js"
            ),
            plain
        );
        assert_eq!(
            of(
                "s.split(/\\/*'/);\nconst g = require('./b');\n",
                "js/app.js"
            ),
            plain
        );
        assert!(of("# import a\n'''\nimport b\n'''\n", "m.py").is_empty());
    }

    #[test]
    fn a_target_names_a_file_by_whole_parts() {
        assert!(names("pkg/a", "pkg/a.py"));
        assert!(names("a", "pkg/a.py"));
        assert!(names("pkg", "pkg/__init__.py"));
        assert!(!names("a", "pkg/ba.py"));
        assert!(!names("_rs/a", "pkg/a.py"));
    }
}
