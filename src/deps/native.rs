//! C and C++: CMake, Meson, Conan, vcpkg, Make, and what an `#include` gives away.

use super::{DepHit, hit};
use crate::cratemap;
use regex::Regex;
use std::sync::LazyLock;

/// `#[[ … ]]`, or `#[=[ … ]=]` when the text holds a `]]`.
static CMAKE_BLOCK_COMMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)#\[\[.*?\]\]|#\[=+\[.*?\]=+\]").unwrap());
static CMAKE_FIND: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)find_package\s*\(\s*([A-Za-z0-9_\-]+)").unwrap());
static CMAKE_PKG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)pkg_(?:check|search)_modules?\s*\(\s*\w+\s+([^)]+)\)").unwrap()
});
/// Dependencies downloaded by the build.
static CMAKE_FETCH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)\b(FetchContent_Declare|ExternalProject_Add|CPM(?:Add|Find|Declare)Package)\s*\(([^)]*)\)",
    )
    .unwrap()
});
/// The repository in `https://host/owner/repo…`, `git@host:owner/repo.git`, `gh:owner/repo@1`
/// or `GITHUB_REPOSITORY owner/repo`.
static REPOSITORY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)(?:://[^/\s]+/|git@[^:\s]+:|\bg[hl]:|_REPOSITORY\s+)[\w.\-]+/([\w\-]+(?:\.[\w\-]+)*)",
    )
    .unwrap()
});
/// `name/1.2`, `name/[>=1.2]`, `name/cci.20230101`: a recipe and its version, in quotes in
/// `conanfile.py` and bare in `conanfile.txt`.
static CONAN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([A-Za-z0-9_+\-.]+)/(?:\[|v?[0-9]|cci\.|system\b)").unwrap());
static MESON_DEP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bdependency\s*\(\s*['"]([^'"]+)['"]"#).unwrap());
static MESON_LIB: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bfind_library\s*\(\s*['"]([^'"]+)['"]"#).unwrap());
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

/// Things the build looks for to compile or document the project, not libraries it links.
fn is_build_tool(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "pkgconfig"
            | "threads"
            | "java"
            | "jni"
            | "python"
            | "python2"
            | "python3"
            | "pythoninterp"
            | "pythonlibs"
            | "perl"
            | "ruby"
            | "git"
            | "doxygen"
            | "sphinx"
            | "flake8"
            | "codecov"
    )
}

fn is_test_library(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "gtest"
            | "gmock"
            | "gtest_main"
            | "googletest"
            | "catch2"
            | "doctest"
            | "cmocka"
            | "cunit"
            | "cppunit"
            | "benchmark"
    )
}

fn library(name: &str, rel: &str, dev: bool) -> DepHit {
    DepHit {
        dev: dev || is_test_library(name),
        ..hit("c", name, rel)
    }
}

/// A linker flag or a wrap file: worth mentioning only when it maps to something, since `-lm`
/// and the dependencies of dependencies are noise.
fn guess(name: &str, rel: &str) -> DepHit {
    DepHit {
        declared: false,
        ..library(name, rel, false)
    }
}

pub(super) fn cmake(rel: &str, content: &str) -> Vec<DepHit> {
    let content = strip_hash_comments(&CMAKE_BLOCK_COMMENT.replace_all(content, ""));
    let found = CMAKE_FIND
        .captures_iter(&content)
        .filter(|c| !is_build_tool(&c[1]))
        .map(|c| library(&c[1], rel, false));
    let modules = CMAKE_PKG
        .captures_iter(&content)
        .flat_map(|c| pkg_modules(&c[1]))
        .map(|name| library(&name, rel, false));
    let fetched = CMAKE_FETCH
        .captures_iter(&content)
        .filter_map(|c| fetched(&c[1], &c[2], rel));
    found.chain(modules).chain(fetched).collect()
}

/// `REQUIRED zlib>=1.2 "glib-2.0 >= 2.50" ${MORE}` -> zlib, glib-2.0
fn pkg_modules(args: &str) -> Vec<String> {
    args.split_whitespace()
        .map(|word| word.trim_matches('"'))
        .filter_map(|word| word.split(['>', '<', '=']).next())
        // Options are in capitals; what is left of `>= 1.2` starts with a digit.
        .filter(|w| w.starts_with(|c: char| c.is_ascii_alphabetic()))
        .filter(|w| !(w.contains('_') && w.chars().all(|c| c.is_ascii_uppercase() || c == '_')))
        .filter(|w| !matches!(*w, "REQUIRED" | "QUIET" | "GLOBAL"))
        .map(str::to_string)
        .collect()
}

/// What `command` downloads. The crate map knows it by its repository or by the name the
/// project gave it. Without a source it is a folder of this project.
fn fetched(command: &str, args: &str, rel: &str) -> Option<DepHit> {
    let repository = REPOSITORY
        .captures(args)
        .map(|c| c[1].trim_end_matches(".git").to_string())
        // `https://zlib.net/fossils/zlib-1.3.tar.gz` is a file, not a repository.
        .filter(|name| !name.contains(".tar") && !name.ends_with(".zip"));
    let sources = [
        "GIT_REPOSITORY",
        "URL",
        "GITHUB_REPOSITORY",
        "GITLAB_REPOSITORY",
    ];
    let remote = args.split_whitespace().any(|w| sources.contains(&w));
    if repository.is_none() && !remote {
        return None;
    }
    let given = args
        .split_whitespace()
        .find(|w| *w != "NAME")
        .filter(|w| w.starts_with(|c: char| c.is_ascii_alphabetic()));
    let names = [repository.as_deref(), given];
    let known = |name: &&str| cratemap::map().lookup("c", name).is_some();
    if let Some(name) = names.into_iter().flatten().find(known) {
        return Some(library(name, rel, false));
    }
    match (repository, given) {
        (Some(name), _) => Some(library(&name, rel, false)),
        // The name of an external project is only the name of a build target.
        (None, Some(target)) if command.eq_ignore_ascii_case("ExternalProject_Add") => {
            Some(guess(target, rel))
        }
        (None, name) => name.map(|name| library(name, rel, false)),
    }
}

pub(super) fn vcpkg(rel: &str, content: &str) -> Vec<DepHit> {
    let Ok(doc) = serde_json::from_str::<serde_json::Value>(content) else {
        return Vec::new();
    };
    let own = doc.get("name").and_then(|n| n.as_str());
    let mut out = Vec::new();
    let mut list = |value: Option<&serde_json::Value>, dev: bool| {
        for d in value.and_then(|v| v.as_array()).into_iter().flatten() {
            let name = d.as_str().or_else(|| d.get("name")?.as_str());
            // `"host": true` runs during the build; a feature may ask for the package itself.
            let host = d.get("host").and_then(|h| h.as_bool()) == Some(true);
            if let Some(name) = name.filter(|n| Some(*n) != own) {
                out.push(library(name, rel, dev || host));
            }
        }
    };
    list(doc.get("dependencies"), false);
    let features = doc.get("features").and_then(|f| f.as_object());
    for (feature, spec) in features.into_iter().flatten() {
        let dev = super::requirements::is_dev_requirements(feature);
        list(spec.get("dependencies"), dev);
    }
    out
}

pub(super) fn conan_txt(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    let mut section = "";
    for line in content.lines().map(str::trim) {
        if let Some(name) = line.strip_prefix('[') {
            section = name.trim_end_matches(']');
        } else if let Some(c) = CONAN.captures(line)
            && section.ends_with("requires")
        {
            // [requires], against [tool_requires], [build_requires] and [test_requires].
            out.push(library(&c[1], rel, section != "requires"));
        }
    }
    out
}

pub(super) fn conan_py(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    for line in strip_hash_comments(content).lines() {
        let dev = ["tool_requires", "build_requires", "test_requires"]
            .iter()
            .any(|k| line.contains(k));
        // The odd pieces between quotes are the string literals.
        for literal in line.split(['"', '\'']).skip(1).step_by(2) {
            if let Some(c) = CONAN.captures(literal) {
                out.push(library(&c[1], rel, dev));
            }
        }
    }
    out
}

pub(super) fn meson(rel: &str, content: &str) -> Vec<DepHit> {
    let content = strip_hash_comments(content);
    let dependencies = MESON_DEP
        .captures_iter(&content)
        .filter(|c| !is_build_tool(&c[1]))
        .map(|c| library(&c[1], rel, false));
    let libraries = MESON_LIB.captures_iter(&content).map(|c| guess(&c[1], rel));
    dependencies.chain(libraries).collect()
}

/// `subprojects/name.wrap`: where Meson downloads `name` from when the system has none.
pub(super) fn meson_wrap(rel: &str, file_name: &str) -> Vec<DepHit> {
    file_name
        .strip_suffix(".wrap")
        .map(|name| guess(name, rel))
        .into_iter()
        .collect()
}

pub(super) fn make(rel: &str, content: &str) -> Vec<DepHit> {
    MAKE_LIB
        .captures_iter(&strip_hash_comments(content))
        .map(|c| guess(&c[1], rel))
        .collect()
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
