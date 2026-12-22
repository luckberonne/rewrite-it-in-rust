//! C and C++: CMake, Meson, Conan, vcpkg, Make, and what an `#include` gives away.

use super::{DepHit, hit};
use regex::Regex;
use std::sync::LazyLock;

/// `#[[ … ]]`, or `#[=[ … ]=]` when the text holds a `]]`.
static CMAKE_BLOCK_COMMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)#\[\[.*?\]\]|#\[=+\[.*?\]=+\]").unwrap());
static CMAKE_FIND: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)find_package\s*\(\s*([A-Za-z0-9_\-]+)").unwrap());
static CMAKE_PKG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)pkg_check_modules\s*\(\s*\w+\s+(?:REQUIRED\s+|QUIET\s+|IMPORTED_TARGET\s+)*([^)]+)\)",
    )
    .unwrap()
});
static CONAN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)["']?([A-Za-z0-9_\-.]+)/\[?[0-9]"#).unwrap());
static MESON_DEP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"dependency\s*\(\s*['"]([^'"]+)['"]"#).unwrap());
static MAKE_LIB: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\s)-l([A-Za-z0-9_+\-]+)").unwrap());

/// Drop `#` comments, leaving a `#` inside quotes alone. Quotes end with the line: an apostrophe
/// in a recipe must not swallow the rest of the file.
fn strip_hash_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let mut quote = None;
        let mut chars = line.char_indices();
        let mut end = line.len();
        while let Some((i, c)) = chars.next() {
            match (quote, c) {
                (_, '\\') => {
                    chars.next();
                }
                (Some(q), c) if c == q => quote = None,
                (None, '"' | '\'') => quote = Some(c),
                (None, '#') => {
                    end = i;
                    break;
                }
                _ => {}
            }
        }
        out.push_str(&line[..end]);
        if end < line.len() {
            out.push('\n');
        }
    }
    out
}

/// Things CMake looks for to build or document the project, not libraries it links.
fn is_build_tool(name: &str) -> bool {
    matches!(
        name,
        "PkgConfig"
            | "Threads"
            | "Java"
            | "JNI"
            | "Python"
            | "Python2"
            | "Python3"
            | "PythonInterp"
            | "PythonLibs"
            | "Perl"
            | "Ruby"
            | "Git"
            | "Doxygen"
            | "Sphinx"
            | "Flake8"
            | "codecov"
    )
}

pub(super) fn cmake(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    let content = strip_hash_comments(&CMAKE_BLOCK_COMMENT.replace_all(content, ""));
    for c in CMAKE_FIND.captures_iter(&content) {
        if !is_build_tool(&c[1]) {
            out.push(hit("c", &c[1], rel));
        }
    }
    for c in CMAKE_PKG.captures_iter(&content) {
        for module in c[1].split_whitespace() {
            let name = module
                .split(['>', '<', '='])
                .next()
                .unwrap_or(module)
                .trim();
            if !name.is_empty() {
                out.push(hit("c", name, rel));
            }
        }
    }
    out
}

pub(super) fn vcpkg(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    if let Ok(v) = serde_json::from_str::<serde_json::Value>(content) {
        for d in v
            .get("dependencies")
            .and_then(|d| d.as_array())
            .into_iter()
            .flatten()
        {
            let name = d
                .as_str()
                .or_else(|| d.get("name").and_then(|n| n.as_str()));
            if let Some(name) = name {
                out.push(hit("c", name, rel));
            }
        }
    }
    out
}

pub(super) fn conan(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    for c in CONAN.captures_iter(&strip_hash_comments(content)) {
        out.push(hit("c", &c[1], rel));
    }
    out
}

pub(super) fn meson(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    for c in MESON_DEP.captures_iter(&strip_hash_comments(content)) {
        out.push(hit("c", &c[1], rel));
    }
    out
}

pub(super) fn make(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    for c in MAKE_LIB.captures_iter(&strip_hash_comments(content)) {
        let mut d = hit("c", &c[1], rel);
        // -lm, -ldl… are noise unless they map to something.
        d.declared = false;
        out.push(d);
    }
    out
}

/// Candidate crate-map keys for a system include, most specific first.
/// `boost/asio.hpp` -> [`boost/asio`, `boost`]; `curl/curl.h` -> [`curl`]; `zlib.h` -> [`zlib`].
pub fn include_keys(include: &str) -> Vec<String> {
    let lower = include.to_ascii_lowercase();
    let parts: Vec<&str> = lower.split('/').collect();
    let strip = |s: &str| -> String {
        let s = s.split('.').next().unwrap_or(s);
        s.to_string()
    };
    let mut keys = Vec::new();
    if parts.len() >= 2 {
        keys.push(format!("{}/{}", parts[0], strip(parts[1])));
        keys.push(parts[0].to_string());
    } else {
        keys.push(strip(parts[0]));
    }
    keys
}
