//! What is only compiled for tests: items behind `#[cfg(test)]`, `#[test]` functions and the files
//! they bring in. None of it ships, so none of it is audited.

use super::source::{Literal, item_end, strip};
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

/// The start of an attribute, up to its path: `#[cfg`, `#![cfg`, `#[tokio::test`.
static RE_ATTR: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"#\s*(!?)\s*\[\s*([A-Za-z_][\w:]*)").unwrap());
static RE_MOD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bmod\s+(?:r#)?(\w+)\s*;").unwrap());
/// Runs on the source as written: the path is a string, which stripped code has lost.
static RE_MOD_PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"#\[path\s*=\s*"([^"]+)"\][^;{]*?\bmod\s+(\w+)\s*;"#).unwrap());

/// The predicates between the commas of `a, all(b, c), d`.
fn predicates(list: &str) -> Vec<&str> {
    let (mut out, mut open, mut start) = (Vec::new(), 0usize, 0);
    for (i, b) in list.bytes().enumerate() {
        match b {
            b'(' => open += 1,
            b')' => open = open.saturating_sub(1),
            b',' if open == 0 => {
                out.push(&list[start..i]);
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(&list[start..]);
    out.retain(|p| !p.trim().is_empty());
    out
}

/// Whether a `cfg` predicate holds only while testing: `test`, `all(test, unix)`, but not
/// `any(test, feature = "mock")`, which also builds without tests.
fn only_in_tests(predicate: &str) -> bool {
    let p = predicate.trim();
    let list = |name: &str| {
        let rest = p.strip_prefix(name)?.trim_start();
        rest.strip_prefix('(')?.strip_suffix(')').map(predicates)
    };
    if let Some(all) = list("all") {
        return all.into_iter().any(only_in_tests);
    }
    if let Some(any) = list("any") {
        return !any.is_empty() && any.into_iter().all(only_in_tests);
    }
    matches!(p, "test" | "doctest")
}

/// `#[test]`, the `#[tokio::test]` of each runtime and the attributes that expand to `#[test]`.
fn marks_a_test(attribute: &str) -> bool {
    matches!(
        attribute.rsplit("::").next().unwrap_or(attribute),
        "test" | "bench" | "rstest" | "test_case" | "wasm_bindgen_test" | "quickcheck"
    )
}

/// Where the block around `at` starts and ends (exclusive); the whole file at the top level.
fn block_around(code: &[u8], at: usize) -> (usize, usize) {
    let mut open = Vec::new();
    for (i, b) in code.iter().enumerate() {
        match b {
            b'{' => open.push(i),
            b'}' => {
                let start = open.pop().unwrap_or(0);
                if start < at && at < i {
                    return (start + 1, i);
                }
            }
            _ => {}
        }
    }
    (0, code.len())
}

/// Blank out everything that only builds for tests, keeping the length and the line numbers, so
/// the code after it is still audited.
pub(super) fn blank_test_items(stripped: &str) -> String {
    let mut code = stripped.as_bytes().to_vec();
    let mut done = 0;
    for c in RE_ATTR.captures_iter(stripped) {
        let (Some(attr), Some(path)) = (c.get(0), c.get(2)) else {
            continue;
        };
        if attr.start() < done {
            continue;
        }
        // The attribute's own `]`, past its arguments.
        let close = item_end(stripped, path.end());
        let args = stripped[path.end()..close].trim();
        let gate = path.as_str() == "cfg"
            && args
                .strip_prefix('(')
                .and_then(|a| a.strip_suffix(')'))
                .is_some_and(only_in_tests);
        let (start, end) = if !gate && !marks_a_test(path.as_str()) {
            continue;
        } else if c.get(1).is_some_and(|m| !m.is_empty()) {
            block_around(&code, attr.start())
        } else {
            (attr.start(), item_end(stripped, close + 1))
        };
        for b in &mut code[start..end] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
        done = end;
    }
    String::from_utf8_lossy(&code).into_owned()
}

/// A file without comments, literals and test items.
pub(super) struct Source {
    /// Relative to the audited directory, with `/`.
    pub path: String,
    pub code: String,
    /// The string literals of that code.
    pub literals: Vec<Literal>,
    /// `mod name;` lines: the files each may stand for, and whether only tests see it.
    declares: Vec<(Vec<String>, bool)>,
}

impl Source {
    pub fn new(path: String, text: &str) -> Self {
        let (stripped, mut literals) = strip(text);
        let code = blank_test_items(&stripped);
        literals.retain(|l| code.as_bytes().get(l.at) == Some(&b'"'));
        let paths: HashMap<&str, &str> = RE_MOD_PATH
            .captures_iter(text)
            .filter_map(|c| Some((c.get(2)?.as_str(), c.get(1)?.as_str())))
            .collect();
        let declares = RE_MOD
            .captures_iter(&stripped)
            .filter_map(|c| {
                let (all, name) = (c.get(0)?, c.get(1)?.as_str());
                let gated = !code[all.range()].starts_with("mod");
                Some((module_files(&path, name, paths.get(name).copied()), gated))
            })
            .collect();
        Source {
            path,
            code,
            literals,
            declares,
        }
    }
}

/// `a/b/../c` as `a/c`.
pub(super) fn clean(path: &str) -> String {
    let mut out: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." if out.last().is_some_and(|p| *p != "..") => {
                out.pop();
            }
            _ => out.push(part),
        }
    }
    out.join("/")
}

/// Where `mod name;` in `file` may live, the likeliest first.
fn module_files(file: &str, name: &str, path: Option<&str>) -> Vec<String> {
    let (dir, base) = file.rsplit_once('/').unwrap_or(("", file));
    if let Some(path) = path {
        return vec![clean(&format!("{dir}/{path}"))];
    }
    let stem = base.strip_suffix(".rs").unwrap_or(base);
    let beside = [format!("{dir}/{name}.rs"), format!("{dir}/{name}/mod.rs")];
    let inside = [
        format!("{dir}/{stem}/{name}.rs"),
        format!("{dir}/{stem}/{name}/mod.rs"),
    ];
    // Any file can be the root of a crate (`tests/cli.rs`, `src/bin/tool.rs`), and a root looks
    // beside itself.
    let candidates = if matches!(stem, "mod" | "lib" | "main") {
        beside.into_iter().chain(inside)
    } else {
        inside.into_iter().chain(beside)
    };
    candidates.map(|p| clean(&p)).collect()
}

/// Test code by its name alone.
pub(super) fn named_as_test(path: &str) -> bool {
    let mut segments: Vec<&str> = path.split('/').collect();
    let stem = segments.pop().unwrap_or("").trim_end_matches(".rs");
    segments
        .iter()
        .any(|dir| matches!(*dir, "tests" | "benches" | "examples" | "fuzz"))
        || stem == "tests"
        || stem.ends_with("_test")
        || stem.ends_with("_tests")
}

/// Which of the files only build for tests. The `mod` that brings a file in decides: a name only
/// speaks for the files nobody declares, so a module that ships cannot hide behind `parse_test.rs`
/// or `src/fuzz/`.
pub(super) fn only_for_tests(files: &[Source]) -> Vec<bool> {
    let index: HashMap<&str, usize> = files
        .iter()
        .enumerate()
        .map(|(i, f)| (f.path.as_str(), i))
        .collect();
    let mut declared_by: Vec<Vec<(usize, bool)>> = vec![Vec::new(); files.len()];
    for (i, file) in files.iter().enumerate() {
        for (candidates, gated) in &file.declares {
            let found = candidates.iter().find_map(|p| index.get(p.as_str()));
            if let Some(&target) = found.filter(|t| **t != i) {
                declared_by[target].push((i, *gated));
            }
        }
    }
    // Starting from "it ships", so files that declare each other are audited, not lost.
    let mut tests: Vec<bool> = files
        .iter()
        .zip(&declared_by)
        .map(|(f, by)| by.is_empty() && named_as_test(&f.path))
        .collect();
    loop {
        let found = (0..files.len()).find(|&i| {
            let by = &declared_by[i];
            !tests[i] && !by.is_empty() && by.iter().all(|&(by, gated)| gated || tests[by])
        });
        match found {
            Some(i) => tests[i] = true,
            None => return tests,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What is left of `src`, line by line, without the lines left empty.
    fn kept(src: &str) -> Vec<String> {
        let code = blank_test_items(src);
        assert_eq!(code.len(), src.len());
        code.lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect()
    }

    #[test]
    fn a_predicate_that_needs_test_gates_the_item() {
        for gate in [
            "test",
            "all(test, unix)",
            "all(unix, test)",
            "all(feature = \"x\", all(not(windows), test))",
            "any(test, doctest)",
            " test ",
        ] {
            let src = format!("#[cfg({gate})]\nmod t {{ fn a() {{}} }}\nfn ships() {{}}\n");
            assert_eq!(kept(&src), ["fn ships() {}"], "{gate}");
        }
    }

    #[test]
    fn a_predicate_that_also_holds_without_test_keeps_the_item() {
        for gate in [
            "not(test)",
            "any(test, feature = \"mock\")",
            "all(unix, not(test))",
            "all(unix, any(test, fuzzing))",
            "feature = \"test\"",
            "attest",
        ] {
            let src = format!("#[cfg({gate})]\nfn ships() {{}}\n");
            assert_eq!(kept(&src).last().unwrap(), "fn ships() {}", "{gate}");
        }
    }

    #[test]
    fn test_functions_outside_a_test_module_are_test_code() {
        let src = "#[test]\n#[should_panic]\nfn a() { b(); }\n#[tokio::test(flavor = \"x\", worker_threads = 2)]\nasync fn c() {}\n#[rstest]\n#[case(Point { x: 1 })]\nfn d(#[case] p: Point) { e(); }\n#[bench]\nfn f(b: &mut Bencher) {}\nfn test() {}\n#[inline]\nfn ships() {}\n";
        assert_eq!(kept(src), ["fn test() {}", "#[inline]", "fn ships() {}"]);
    }

    #[test]
    fn an_inner_attribute_covers_its_block_only() {
        let src = "mod t {\n#![cfg(test)]\nfn a() {}\n}\nfn ships() {}\n";
        assert_eq!(kept(src), ["mod t {", "}", "fn ships() {}"]);
        assert!(kept("#![cfg(test)]\nfn a() {}\n").is_empty());
        assert!(kept("#![cfg(all(test, unix))]\nfn a() {}\n").is_empty());
    }

    #[test]
    fn a_gated_field_arm_or_parameter_does_not_take_what_follows() {
        let src = "struct S {\n#[cfg(test)]\nseen: Vec<u8>,\nptr: *mut u8,\n}\nfn f(\n#[cfg(test)] log: u8\n) {\nmatch x {\n#[cfg(test)]\nA => one(1, 2),\nB => two(),\n#[cfg(test)]\n_ => {}\n}\n}\n#[cfg(test)]\nfn g<A, B>() where A: X, B: Y { 1 }\nfn ships() {}\n";
        assert_eq!(
            kept(src),
            [
                "struct S {",
                "ptr: *mut u8,",
                "}",
                "fn f(",
                ") {",
                "match x {",
                "B => two(),",
                "}",
                "}",
                "fn ships() {}"
            ]
        );
    }

    /// The files among `files` that ship.
    fn shipped(files: &[(&str, &str)]) -> Vec<String> {
        let sources: Vec<Source> = files
            .iter()
            .map(|(path, text)| Source::new(path.to_string(), text))
            .collect();
        let tests = only_for_tests(&sources);
        sources
            .into_iter()
            .zip(tests)
            .filter(|(_, test)| !test)
            .map(|(s, _)| s.path)
            .collect()
    }

    #[test]
    fn a_name_speaks_for_files_that_nobody_declares() {
        assert_eq!(
            shipped(&[
                ("src/main.rs", ""),
                ("src/tests.rs", ""),
                ("src/parse_test.rs", ""),
                ("src/latest.rs", ""),
                ("tests/cli.rs", "mod common;"),
                ("tests/common/mod.rs", ""),
                ("examples/demo/src/main.rs", "mod a;"),
                ("examples/demo/src/a.rs", ""),
            ]),
            ["src/main.rs", "src/latest.rs"]
        );
    }

    #[test]
    fn the_mod_that_brings_a_file_in_decides() {
        let main = "mod fuzz;\nmod parse_test;\n#[cfg(test)]\nmod helpers;\n#[cfg(all(test, unix))]\n#[path = \"other/checks.rs\"]\nmod checks;\nmod a;\n";
        assert_eq!(
            shipped(&[
                ("src/main.rs", main),
                ("src/fuzz/mod.rs", "mod engine;"),
                ("src/fuzz/engine.rs", ""),
                ("src/parse_test.rs", ""),
                ("src/helpers.rs", "mod inner;"),
                ("src/helpers/inner.rs", ""),
                ("src/other/checks.rs", ""),
                ("src/a.rs", "#[cfg(test)]\nmod tests;\n"),
                ("src/a/tests.rs", ""),
            ]),
            [
                "src/main.rs",
                "src/fuzz/mod.rs",
                "src/fuzz/engine.rs",
                "src/parse_test.rs",
                "src/a.rs"
            ]
        );
    }

    #[test]
    fn a_file_that_ships_once_ships() {
        let files = [
            ("src/lib.rs", "#[cfg(test)]\nmod util;\n"),
            ("src/main.rs", "mod util;\n"),
            ("src/util.rs", ""),
        ];
        assert_eq!(shipped(&files).len(), 3);
        // Files that declare each other must not vanish.
        let files = [("src/a.rs", "mod b;"), ("src/b.rs", "mod a;")];
        assert_eq!(shipped(&files).len(), 2);
    }
}
