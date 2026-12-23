//! Test frameworks and single-header libraries that a project carries along as one file.
//!
//! Nobody ports `greatest.h` with the code under test: it is the test side, and the module to port is
//! somewhere else. A file counts only if it says what it is in its own first lines, and, for a test
//! framework, if nothing but tests includes it: a project that is a framework itself has its header
//! included by code that is not a test, or by nobody.

use super::LeftOut;
use super::read::FileRec;
use crate::graph::RawImport;
use crate::lang::Lang;
use regex::Regex;
use std::sync::LazyLock;

pub(super) const TEST_FRAMEWORK: &str =
    "vendored test framework, as its header says, and only tests include it";
pub(super) const SINGLE_HEADER: &str = "vendored single-header library (stb), as its header says: a dependency to replace with a crate, not code to port";

/// How much of the start of a file says what it is.
const HEAD: usize = 4096;

/// What test frameworks write at the top: their name in the banner, or their include guard.
static FRAMEWORK: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(concat!(
        r"(?i)(\bGREATEST_VERSION_MAJOR\b|#\s*ifndef\s+GREATEST_H\b",
        r"|#\s*(ifndef\s+MUNIT_H\b|if\s+!defined\(MUNIT_H\))",
        r"|ThrowTheSwitch\.org|#\s*ifndef\s+UNITY_FRAMEWORK_H\b",
        r"|Catch2? v\d+\.\d+|C\+\+ Test Framework",
        r"|doctest\.h\s+-\s+the lightest|DOCTEST_LIBRARY_INCLUDED",
        r"|Acutest\s+--)",
    ))
    .unwrap()
});

/// `stb_image - v2.28 - public domain image loader`: how Sean Barrett's libraries introduce themselves.
static SINGLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\W*stb_\w+(\.h)?\s+-\s+v\d+\.\d+").unwrap());

fn head(content: &str) -> &str {
    let mut end = content.len().min(HEAD);
    while !content.is_char_boundary(end) {
        end -= 1;
    }
    &content[..end]
}

fn is_header(rel: &str) -> bool {
    rel.rsplit('.')
        .next()
        .is_some_and(|e| matches!(e, "h" | "hpp" | "hh" | "hxx"))
}

/// A single-header library that says so: left out wherever it is used from.
pub(super) fn single_header(rel: &str, lang: Lang, content: &str) -> Option<&'static str> {
    let c = matches!(lang, Lang::C | Lang::Cpp) && is_header(rel);
    (c && SINGLE.is_match(head(content))).then_some(SINGLE_HEADER)
}

/// The header of a test framework: not yet left out, that depends on who includes it.
pub(super) fn is_test_framework(rel: &str, lang: Lang, content: &str) -> bool {
    matches!(lang, Lang::C | Lang::Cpp) && is_header(rel) && FRAMEWORK.is_match(head(content))
}

/// `stb_image` for `#include "vendor/stb_image.h"`: the name the crate map knows the library by.
pub(super) fn stb_key(include: &str) -> Option<String> {
    let file = include.rsplit('/').next()?.to_ascii_lowercase();
    let stem = file.strip_suffix(".h")?;
    stem.starts_with("stb_").then(|| stem.to_string())
}

fn names(import: &RawImport, file: &str) -> bool {
    let (RawImport::Include(path) | RawImport::SysInclude(path)) = import else {
        return false;
    };
    let name = file.rsplit('/').next().unwrap_or(file);
    path == file || path.rsplit('/').next() == Some(name)
}

/// Take the frameworks that only tests include out of `files`, and say so.
pub(super) fn leave_out(files: &mut Vec<FileRec>, left_out: &mut Vec<LeftOut>) {
    let only_tests: Vec<String> = files
        .iter()
        .filter(|f| f.framework)
        .filter(|f| {
            let users: Vec<&FileRec> = files
                .iter()
                .filter(|o| o.rel != f.rel && o.imports.iter().any(|i| names(i, &f.rel)))
                .collect();
            !users.is_empty() && users.iter().all(|u| u.is_test || u.framework)
        })
        .map(|f| f.rel.clone())
        .collect();
    for rel in only_tests {
        if let Some(at) = files.iter().position(|f| f.rel == rel) {
            let f = files.remove(at);
            left_out.push(LeftOut {
                file: f.rel,
                code: f.code,
                reason: TEST_FRAMEWORK,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frameworks_are_known_by_their_own_text() {
        let greatest =
            "/*\n * Copyright (c) 2011 Scott Vokes\n */\n#ifndef GREATEST_H\n#define GREATEST_H\n";
        let doctest = "// ======\n// doctest.h - the lightest feature-rich C++ single-header testing framework\n";
        let catch = "/*\n *  Catch v2.13.9\n *  Generated: 2022-04-12\n */\n";
        for (rel, lang, text) in [
            ("greatest.h", Lang::C, greatest),
            ("doctest.h", Lang::Cpp, doctest),
            ("catch.hpp", Lang::Cpp, catch),
        ] {
            assert!(is_test_framework(rel, lang, text), "{rel}");
        }
        // Code that only talks about them, or is a header of the project.
        let own = "// A wrapper for the greatest test runner.\n#ifndef OWN_H\n#define OWN_H\n";
        assert!(!is_test_framework("own.h", Lang::C, own));
        assert!(!is_test_framework("greatest.c", Lang::C, greatest));
    }

    #[test]
    fn stb_libraries_introduce_themselves() {
        let stb = "/* stb_image - v2.28 - public domain image loader - http://nothings.org/stb\n";
        assert_eq!(
            single_header("stb_image.h", Lang::C, stb),
            Some(SINGLE_HEADER)
        );
        assert_eq!(stb_key("vendor/stb_image.h").as_deref(), Some("stb_image"));
        assert_eq!(stb_key("image.h"), None);
        let mention = "// uses stb_image to load pictures\nint x;\n";
        assert_eq!(single_header("a.h", Lang::C, mention), None);
    }
}
