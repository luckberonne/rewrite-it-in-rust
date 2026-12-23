//! The text of a project's tests: each test function with its attributes and its assertions, read
//! as written (without comments), so that two commits can be compared by what the tests say.

use crate::gaps::{Source, close_of, marks_a_test, parse};
use regex::Regex;
use std::collections::HashMap;
use std::path::Path;
use std::sync::LazyLock;

static ASSERT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\b(?:debug_)?(?:prop_)?assert\w*\s*!\s*[(\[{]").expect("a fixed pattern")
});
static LET_IGNORED: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\blet\s+_\s*(?::[^=]+)?=").expect("a fixed pattern"));

/// One function that the project's tests are made of.
pub(super) struct TestFn {
    pub file: String,
    pub name: String,
    pub line: usize,
    /// It is a test: `#[test]` or the like. A helper is not, but its assertions count somewhere.
    pub is_test: bool,
    /// Its own attributes and those of the blocks around it, without spaces.
    pub attrs: Vec<String>,
    /// Assertions in the order written, without spaces.
    pub asserts: Vec<String>,
    pub let_ignored: usize,
    /// `return` at the top level of the body: an exit before the assertions.
    pub early_returns: usize,
    pub empty: bool,
}

/// Every function of the Rust files under `dir` that is test code, or has assertions.
pub(super) fn read(dir: &Path) -> Result<Vec<TestFn>, String> {
    let mut walk = ignore::WalkBuilder::new(dir);
    walk.standard_filters(false)
        .hidden(true)
        .filter_entry(|e| e.file_name() != "target");
    let mut files: Vec<_> = walk
        .build()
        .filter_map(Result::ok)
        .map(ignore::DirEntry::into_path)
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .collect();
    files.sort();
    let mut out = Vec::new();
    for path in files {
        let rel = path.strip_prefix(dir).unwrap_or(&path);
        let name = rel.to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{name}: {e}"))?;
        // A file under `tests/` is test code even where the attributes do not say so.
        let in_tests = rel.components().any(|c| c.as_os_str() == "tests");
        out.extend(functions(&text, &name, in_tests));
    }
    Ok(out)
}

fn functions(text: &str, file: &str, in_tests: bool) -> Vec<TestFn> {
    let src = Source::new(text);
    let parsed = parse(&src);
    let mut out = Vec::new();
    for f in &parsed.funcs {
        let Some((open, end)) = f.body else { continue };
        let asserts = assertions(&src, open, end);
        let is_test = f.attrs.iter().any(|a| marks_a_test(a));
        if !is_test && !f.test_code && !in_tests && asserts.is_empty() {
            continue;
        }
        let body = src.slice(&src.code, open + 1, end - 1);
        out.push(TestFn {
            file: file.to_string(),
            name: f.name.clone(),
            line: f.line,
            is_test,
            attrs: f.outer.iter().chain(&f.attrs).cloned().collect(),
            asserts,
            let_ignored: LET_IGNORED.find_iter(&body).count(),
            early_returns: top_level_returns(&body),
            empty: body.trim().is_empty(),
        });
    }
    out
}

/// `return` at depth one of the body, counting the braces of the body itself as depth zero.
fn top_level_returns(body: &str) -> usize {
    let (mut depth, mut count) = (0usize, 0);
    let chars: Vec<char> = body.chars().collect();
    for (i, c) in chars.iter().enumerate() {
        match c {
            '{' | '(' | '[' => depth += 1,
            '}' | ')' | ']' => depth = depth.saturating_sub(1),
            'r' if depth == 0
                && chars[i..].iter().take(6).collect::<String>() == "return"
                && (i == 0 || !chars[i - 1].is_alphanumeric() && chars[i - 1] != '_')
                && !chars
                    .get(i + 6)
                    .is_some_and(|n| n.is_alphanumeric() || *n == '_') =>
            {
                count += 1;
            }
            _ => {}
        }
    }
    count
}

/// What an assertion says, as one string: no spaces, no trailing comma.
fn normal(text: &str) -> String {
    let mut s: String = text.chars().filter(|c| !c.is_whitespace()).collect();
    for tail in [",)", ",]", ",}"] {
        if s.ends_with(tail) {
            s.truncate(s.len() - 2);
            s.push(tail.chars().nth(1).unwrap_or(')'));
        }
    }
    s
}

fn assertions(src: &Source, open: usize, end: usize) -> Vec<String> {
    let body: String = src.code[open..end].iter().collect();
    ASSERT
        .find_iter(&body)
        .map(|m| {
            let from = open + body[..m.start()].chars().count();
            let paren = from + body[m.start()..m.end()].chars().count() - 1;
            normal(&src.slice(&src.plain, from, close_of(&src.code, paren)))
        })
        .collect()
}

/// How many times each assertion is written in the project, test code or not.
pub(super) fn totals(fns: &[TestFn]) -> HashMap<&str, usize> {
    let mut n = HashMap::new();
    for a in fns.iter().flat_map(|f| &f.asserts) {
        *n.entry(a.as_str()).or_insert(0) += 1;
    }
    n
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_assertions_attributes_and_exits_of_each_test() {
        let text = "#[cfg(test)]\nmod t {\n    #[test]\n    #[ignore]\n    fn a() {\n        // assert!(false);\n        assert_eq!( f(1),\n 2 , \"x\");\n        let _ = g();\n        if x { return; }\n        return;\n    }\n    fn helper() { assert!(ok, \"a, b\",); }\n}\n";
        let fns = functions(text, "src/a.rs", false);
        let a = &fns[0];
        assert!(a.is_test && a.attrs.contains(&"#[ignore]".to_string()));
        assert_eq!(a.asserts, ["assert_eq!(f(1),2,\"x\")"]);
        assert_eq!((a.let_ignored, a.early_returns), (1, 1));
        assert_eq!(fns[1].asserts, ["assert!(ok,\"a,b\")"]);
        assert!(!fns[1].is_test);
    }
}
