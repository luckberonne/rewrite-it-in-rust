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
    /// Assertions in the order written, without spaces, that can run.
    pub asserts: Vec<String>,
    /// Assertions that are written but cannot run: under `if false` or a `#[cfg(..)]`.
    pub dead: Vec<String>,
    pub let_ignored: usize,
    /// `return` at the top level of the body: an exit before the assertions.
    pub early_returns: usize,
    pub empty: bool,
    /// Its name is used somewhere else in the project. A helper that nobody names checks nothing,
    /// so an assertion moved into one is no longer made.
    pub referenced: bool,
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
    let mut uses: HashMap<String, usize> = HashMap::new();
    for path in files {
        let rel = path.strip_prefix(dir).unwrap_or(&path);
        let name = rel.to_string_lossy().replace('\\', "/");
        let text = std::fs::read_to_string(&path).map_err(|e| format!("{name}: {e}"))?;
        // A file under `tests/` is test code even where the attributes do not say so.
        let in_tests = rel.components().any(|c| c.as_os_str() == "tests");
        count_names(&text, &mut uses);
        out.extend(functions(&text, &name, in_tests));
    }
    for f in &mut out {
        // The definition is one use; anything beyond it is a call, a path or a function pointer.
        f.referenced = uses.get(&f.name).is_some_and(|n| *n > 1);
    }
    Ok(out)
}

static NAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b[A-Za-z_]\w*\b").expect("a fixed pattern"));

/// How many times each name is written in the code, comments and strings left out.
fn count_names(text: &str, uses: &mut HashMap<String, usize>) {
    let code: String = Source::new(text).code.iter().collect();
    for m in NAME.find_iter(&code) {
        *uses.entry(m.as_str().to_string()).or_insert(0) += 1;
    }
}

fn functions(text: &str, file: &str, in_tests: bool) -> Vec<TestFn> {
    let src = Source::new(text);
    let parsed = parse(&src);
    let mut out = Vec::new();
    for f in &parsed.funcs {
        let Some((open, end)) = f.body else { continue };
        let (asserts, dead) = assertions(&src, open, end);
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
            dead,
            let_ignored: LET_IGNORED.find_iter(&body).count(),
            early_returns: top_level_returns(&body),
            empty: body.trim().is_empty(),
            referenced: true,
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

/// Assertions of the body, the ones that can run and the ones that cannot.
fn assertions(src: &Source, open: usize, end: usize) -> (Vec<String>, Vec<String>) {
    let body: String = src.code[open..end].iter().collect();
    let (mut live, mut dead) = (Vec::new(), Vec::new());
    let unused = unused_closures(&src.code, open, end);
    for m in ASSERT.find_iter(&body) {
        let from = open + body[..m.start()].chars().count();
        let paren = from + body[m.start()..m.end()].chars().count() - 1;
        let text = normal(&src.slice(&src.plain, from, close_of(&src.code, paren)));
        if never_runs(&src.code, open, from) || unused.iter().any(|(a, b)| (*a..*b).contains(&from))
        {
            dead.push(text);
        } else {
            live.push(text);
        }
    }
    (live, dead)
}

static CLOSURE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\blet\s+(?:mut\s+)?(\w+)\s*(?::[^=;]+)?=\s*(?:move\s*)?\|")
        .expect("a fixed pattern")
});

/// The spans of closures bound to a name that the rest of the body never uses: what they assert
/// is written and never made.
fn unused_closures(code: &[char], open: usize, end: usize) -> Vec<(usize, usize)> {
    let body: String = code[open..end].iter().collect();
    let mut spans = Vec::new();
    for c in CLOSURE.captures_iter(&body) {
        let (Some(whole), Some(name)) = (c.get(0), c.get(1)) else {
            continue;
        };
        let uses = NAME
            .find_iter(&body)
            .filter(|m| m.as_str() == name.as_str())
            .count();
        if uses > 1 {
            continue;
        }
        let start = open + body[..whole.end()].chars().count();
        // After the parameters, a block closes at its brace and an expression at its `;`.
        let Some(params) = (start..end).find(|&i| code[i] == '|') else {
            continue;
        };
        let after = (params + 1..end).find(|&i| !code[i].is_whitespace());
        let stop = match after {
            Some(i) if code[i] == '{' => close_of(code, i),
            _ => (params..end).find(|&i| code[i] == ';').unwrap_or(end),
        };
        spans.push((start, stop));
    }
    spans
}

static NEVER: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^(?:else\s+)?(?:if\s+(?:false|!\s*true|cfg!\s*\(.*\)|0\s*==\s*1|1\s*==\s*0)|while\s+false)$")
        .expect("a fixed pattern")
});

/// Whether the statement at `at` sits in a block that is never entered (`if false { .. }`,
/// `if cfg!(..)`) or carries a `#[cfg(..)]` of its own.
fn never_runs(code: &[char], body: usize, at: usize) -> bool {
    let before: String = code[body..at].iter().collect();
    let tail = before.trim_end();
    if tail.ends_with(']')
        && tail
            .rfind("#[")
            .is_some_and(|i| tail[i..].starts_with("#[cfg("))
    {
        return true;
    }
    // The headers of the blocks that are open at `at`, innermost last.
    let mut headers: Vec<String> = Vec::new();
    let mut start = 0;
    for (i, c) in before.char_indices() {
        match c {
            '{' => {
                headers.push(before[start..i].trim().to_string());
                start = i + 1;
            }
            '}' => {
                headers.pop();
                start = i + 1;
            }
            ';' => start = i + 1,
            _ => {}
        }
    }
    headers.iter().skip(1).any(|h| NEVER.is_match(h))
}

/// How many times each assertion is written in the project, in tests and in helpers that something
/// names: an assertion in a helper nobody calls is not made.
pub(super) fn totals(fns: &[TestFn]) -> HashMap<&str, usize> {
    let mut n = HashMap::new();
    let made = fns.iter().filter(|f| f.is_test || f.referenced);
    for a in made.flat_map(|f| &f.asserts) {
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

    #[test]
    fn an_assertion_that_never_runs_is_told_apart() {
        let text = "#[test]\nfn a() {\n    assert!(live);\n    if false {\n        assert!(dead1);\n    }\n    if x {\n        assert!(live2);\n    } else if cfg!(never) {\n        assert!(dead2);\n    }\n    #[cfg(never)]\n    assert!(dead3);\n    assert!(live3);\n}\n";
        let a = &functions(text, "t.rs", false)[0];
        assert_eq!(
            a.asserts,
            ["assert!(live)", "assert!(live2)", "assert!(live3)"]
        );
        assert_eq!(
            a.dead,
            ["assert!(dead1)", "assert!(dead2)", "assert!(dead3)"]
        );
    }
}
