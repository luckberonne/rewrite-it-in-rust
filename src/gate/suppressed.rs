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

/// How many lint attributes the Rust files under `dir` have. Build output is not the project.
pub(super) fn count(dir: &Path) -> usize {
    let mut walk = ignore::WalkBuilder::new(dir);
    walk.standard_filters(false)
        .hidden(true)
        .filter_entry(|e| e.file_name() != "target");
    walk.build()
        .filter_map(Result::ok)
        .filter(|e| e.path().extension().is_some_and(|x| x == "rs"))
        .filter_map(|e| std::fs::read_to_string(e.path()).ok())
        .map(|text| {
            text.lines()
                .filter(|l| ALLOW.is_match(l.trim_start()))
                .count()
        })
        .sum()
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
        let _ = std::fs::remove_dir_all(&dir);
    }
}
