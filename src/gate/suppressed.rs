//! Lints switched off in the code: `#[allow(..)]` and `#![allow(..)]` that the base did not have.
//!
//! A green clippy is the cheapest thing to fake: one attribute at the top of a file does it, also
//! inside `cfg_attr`.

use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

static ALLOW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^#!?\[\s*(?:(?:allow|expect)\s*\(|cfg_attr\s*\([^\]]*\b(?:allow|expect)\s*\()")
        .expect("a fixed pattern")
});

/// A macro that takes the name of one the standard library gives the tests: with it, `assert_eq!`
/// in a test that nobody touched does nothing.
static SHADOW: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bmacro_rules!\s*(?:assert\w*|debug_assert\w*|panic|unreachable|todo|unimplemented|matches)\b")
        .expect("a fixed pattern")
});

/// How many Rust files under `dir` have lines that match `pattern`.
fn lines_matching(dir: &Path, pattern: &Regex, trim: bool) -> usize {
    let mut walk = ignore::WalkBuilder::new(dir);
    walk.standard_filters(false)
        .hidden(true)
        .filter_entry(|e| e.file_name() != "target");
    walk.build()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "rs"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .map(|text| {
            if trim {
                text.lines()
                    .filter(|l| pattern.is_match(l.trim_start()))
                    .count()
            } else {
                pattern.find_iter(&text).count()
            }
        })
        .sum()
}

/// How many lint attributes the Rust files under `dir` have. Build output is not the project.
pub(super) fn count(dir: &Path) -> usize {
    lines_matching(dir, &ALLOW, true)
}

/// How many macros named like the standard assertions the Rust files under `dir` define.
pub(super) fn shadows(dir: &Path) -> usize {
    lines_matching(dir, &SHADOW, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_inner_and_outer_attributes_but_not_text() {
        let dir = std::env::temp_dir().join(format!("riir-gate-allow-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(
            dir.join("src/a.rs"),
            "#![allow(warnings)]\n#[allow(dead_code)]\n  #[expect(unused)]\n// #[allow(x)] in a comment is skipped by the line start\nlet s = \"#[allow(\";\n#![cfg_attr(not(test), allow(dead_code))]\n",
        )
        .unwrap();
        assert_eq!(count(&dir), 4);
        std::fs::write(
            dir.join("src/b.rs"),
            "macro_rules! assert_eq { ($($t:tt)*) => {}; }\nmacro_rules! mine { () => {}; }\n",
        )
        .unwrap();
        assert_eq!(shadows(&dir), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
