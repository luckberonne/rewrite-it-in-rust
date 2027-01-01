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

/// The code of a file twice, byte for byte alike but for what strings hold.
struct Tokens {
    /// Without comments and, in Python, docstrings.
    code: String,
    /// The same with the inside of every string blanked: what is found here is code.
    bare: String,
}

impl Tokens {
    fn push(&mut self, c: char) {
        self.code.push(c);
        self.bare.push(c);
    }
}

fn tokens(text: &str, path: &str) -> Tokens {
    let s: Vec<char> = text.chars().collect();
    let hash = hash_comments(path);
    let python = matches!(kind(path), "py" | "pyw");
    let script = matches!(kind(path), "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs");
    let mut out = Tokens {
        code: String::new(),
        bare: String::new(),
    };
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
                .code
                .trim_end()
                .chars()
                .last()
                .is_none_or(|p| "(,=:[!&|?{};+-*%<>~^".contains(p));
        if !(matches!(c, '"' | '\'' | '`') || regex) {
            out.push(c);
            i += 1;
            continue;
        }
        let triple = python && (starts(i, "\"\"\"") || starts(i, "'''"));
        let width = if triple { 3 } else { 1 };
        let line = out.code.rsplit('\n').next().unwrap_or("").trim_start();
        // A string that is a statement of its own says nothing to the program, raw or not.
        let docstring = triple && line.len() <= 2 && line.chars().all(|p| "rRuUbBfF".contains(p));
        let prefix = line.len();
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
        let inside = end.min(s.len());
        let end = (end + width).min(s.len());
        if docstring {
            out.code.truncate(out.code.len() - prefix);
            out.bare.truncate(out.bare.len() - prefix);
        } else {
            for (at, &ch) in s.iter().enumerate().take(end).skip(i) {
                out.code.push(ch);
                if at < i + width || at >= inside || ch == '\n' {
                    out.bare.push(ch);
                } else {
                    out.bare.extend(std::iter::repeat_n(' ', ch.len_utf8()));
                }
            }
        }
        i = end;
    }
    out
}

/// The code without its comments and, in Python, its docstrings. Strings stay.
pub(crate) fn code(text: &[u8], path: &str) -> String {
    tokens(&String::from_utf8_lossy(text), path).code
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

/// Is the match code? One that starts inside a string is not: `"moved from 'x'"` imports nothing.
fn starts_outside_a_string(at: &regex::Captures, code: &str, bare: &str) -> bool {
    let all = at.get(0).map_or("", |m| m.as_str());
    let lead = all.len() - all.trim_start().len();
    let i = at.get(0).map_or(0, |m| m.start()) + lead;
    bare.as_bytes().get(i) == code.as_bytes().get(i)
}

/// The modules and files that the code of `path` imports, as paths: `pkg/a`, `hex.h`.
pub(crate) fn targets(code: &str, path: &str) -> Vec<String> {
    let Tokens { code, bare } = tokens(code, path);
    // Matched on the code with its strings, where the names are, and kept when it starts outside one.
    let real = |at: &regex::Captures| starts_outside_a_string(at, &code, &bare);
    let mut found = Vec::new();
    match kind(path) {
        "py" | "pyw" => {
            // One statement a line: what is in brackets or after a backslash goes on.
            let mut joined = String::new();
            let mut open = 0i32;
            for line in bare.lines() {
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
            for c in DYNAMIC.captures_iter(&code).filter(real) {
                found.push(python(path, &c[1], &c[2]));
            }
        }
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" => {
            for c in SCRIPT.captures_iter(&code).filter(real) {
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
            found.extend(
                INCLUDE
                    .captures_iter(&code)
                    .filter(real)
                    .map(|c| beside("", 0, &c[1])),
            );
        }
        "pl" | "pm" => {
            found.extend(
                PERL.captures_iter(&code)
                    .filter(real)
                    .map(|c| c[1].replace("::", "/")),
            );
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

/// Is `file` what `from` gets when it imports `target`? One that only ends the same, in a folder
/// that is not above `from`, is another.
pub(crate) fn finds(target: &str, file: &str, from: &str) -> bool {
    if !names(target, file) {
        return false;
    }
    let stem = without_ending(file);
    let folder = [stem]
        .into_iter()
        .chain(stem.strip_suffix("/__init__"))
        .chain(stem.strip_suffix("/index"))
        .find_map(|s| s.strip_suffix(target));
    let folder = folder.unwrap_or_default().trim_end_matches('/');
    let above = |folder: &str| {
        folder.is_empty()
            || from
                .strip_prefix(folder)
                .is_some_and(|r| r.starts_with('/'))
    };
    above(folder)
        || ["src", "lib", "include"].iter().any(|own| {
            folder.strip_suffix(own).is_some_and(|f| {
                (f.is_empty() || f.ends_with('/')) && above(f.trim_end_matches('/'))
            })
        })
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
    fn what_a_string_holds_is_no_code() {
        for text in [
            "OPEN = \"(\"\nSMILEY = ':('\nfrom pkg import a\n",
            "# (\nfrom pkg import a\n",
        ] {
            assert_eq!(of(text, "m.py"), ["pkg", "pkg/a"], "{text}");
        }
        for text in [
            "HINT = \"to try: import zz\"\n",
            "HELP = \"\"\"\nfrom zz import a\n\"\"\"\n",
            "def f():\n    r\"\"\"import zz\"\"\"\n",
            "x = \"import_module('zz')\"\n",
        ] {
            assert!(of(text, "m.py").is_empty(), "{text}");
        }
        assert!(
            of(
                "const hint = \"moved from 'zz'\";\nlog(`require('zz')`);\n",
                "a.js"
            )
            .is_empty()
        );
        assert_eq!(of("x = import_module(\"zz\")\n", "m.py"), ["zz"]);
    }

    #[test]
    fn a_target_names_a_file_by_whole_parts() {
        assert!(names("pkg/a", "pkg/a.py"));
        assert!(names("a", "pkg/a.py"));
        assert!(names("pkg", "pkg/__init__.py"));
        assert!(!names("a", "pkg/ba.py"));
        assert!(!names("_rs/a", "pkg/a.py"));
    }

    #[test]
    fn an_import_finds_the_files_beside_and_above() {
        for (target, file, from) in [
            ("helpers", "legacy/helpers.py", "legacy/tool.py"),
            ("pkg/a", "src/pkg/a.py", "src/pkg/main.py"),
            ("pkg", "src/pkg/__init__.py", "src/pkg/main.py"),
            ("js/b", "js/b/index.js", "js/app.js"),
            ("hex.h", "include/hex.h", "src/hex.c"),
            ("Foo/Bar", "lib/Foo/Bar.pm", "bin/tool.pl"),
        ] {
            assert!(finds(target, file, from), "{from}: {target} is {file}");
        }
        for (target, file, from) in [
            ("utils", "tests/utils.py", "legacy/tool.py"),
            ("a", "legacy2/a.py", "legacy/tool.py"),
            ("json", "legacy/myjson.py", "legacy/tool.py"),
        ] {
            assert!(!finds(target, file, from), "{from}: {target} is no {file}");
        }
    }
}
