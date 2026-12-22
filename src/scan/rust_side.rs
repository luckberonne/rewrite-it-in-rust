//! The Rust side of a migration in progress.
//!
//! Once a port has started, the tree also holds scripts, build files and tests that exist
//! because of the new crates. They are neither work to do nor legacy code, so they stay out of
//! the report. What must not get lost with them is real code that happens to sit next to a
//! `Cargo.toml`: bindings, or modules that have not been ported yet.
//!
//! The rule goes area by area. An area is the folder of a crate, or a folder called `rust`, `rs`
//! or `crates` that holds one. The root of the scan never is: a port that lives at the root
//! shares it with the program it replaces.
//!
//! 1. A folder with a package manifest of another ecosystem (`pyproject.toml`, `package.json`…)
//!    is a program or a binding of its own, wherever it is: it counts.
//! 2. In the rest of an area, tests, build files and helper folders are support. Where the name
//!    says that everything is Rust (`rust/`, `app-rs/`), loose scripts are too, and so are C
//!    headers, which declare what the Rust code exports.
//! 3. If anything else is left, the area also holds legacy code, and all of it counts.

use super::classify;
use crate::graph::dir_of;
use crate::lang::{self, Family, Lang};
use serde::Serialize;
use std::collections::{BTreeSet, HashSet};

/// Files that belong to the Rust side of a port, left out of every count.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct RustSide {
    pub files: usize,
    /// The folders they are in.
    pub dirs: Vec<String>,
}

/// Folders next to a crate whose contents help to build, check or release it.
const HELPER_DIRS: &[&str] = &["scripts", "script", "tools", "ci", "hack", "xtask"];

/// Shell scripts that only build or check what is next to them.
const HELPER_SCRIPTS: &[&str] = &[
    "build", "test", "tests", "check", "lint", "ci", "bench", "coverage", "release", "fmt",
];

/// Where a port keeps the program it is compared with.
const LEGACY_DIRS: &[&str] = &["legacy", "old", "original", "upstream"];

/// The folders of a project that decide what belongs to the port.
#[derive(Default)]
pub(super) struct Areas {
    /// Folders with a `Cargo.toml`, except the root.
    crates: HashSet<String>,
    /// Folders that contain one of those, at any depth.
    above_crates: HashSet<String>,
    /// Folders with a package manifest of another ecosystem.
    packages: HashSet<String>,
}

/// The area a file is in.
struct Area<'a> {
    dir: &'a str,
    /// Its name, or that of a folder around it, says that it is all Rust.
    named: bool,
}

impl Areas {
    pub(super) fn add_crate(&mut self, dir: &str) {
        if dir.is_empty() {
            return;
        }
        self.crates.insert(dir.to_string());
        let mut above = dir_of(dir);
        while !above.is_empty() && self.above_crates.insert(above.to_string()) {
            above = dir_of(above);
        }
    }

    pub(super) fn add_package(&mut self, dir: &str) {
        self.packages.insert(dir.to_string());
    }

    /// `rust/` with a crate in it or anywhere below, or a crate in `app-rs/`.
    fn is_named_area(&self, dir: &str) -> bool {
        let name = dir.rsplit('/').next().unwrap_or(dir).to_ascii_lowercase();
        let holds_rust = matches!(name.as_str(), "rust" | "rs" | "crates");
        let is_crate = self.crates.contains(dir);
        (holds_rust && (is_crate || self.above_crates.contains(dir)))
            || (is_crate && is_rust_name(&name))
    }

    /// The area of whatever is in `dir`, unless it belongs to a package of its own.
    fn of<'a>(&self, dir: &'a str) -> Option<Area<'a>> {
        let mut at = dir;
        while !at.is_empty() {
            if self.packages.contains(at) {
                return None;
            }
            let named = self.is_named_area(at);
            if named || self.crates.contains(at) {
                let around = |mut dir: &str| {
                    while !dir.is_empty() {
                        if self.is_named_area(dir) {
                            return true;
                        }
                        dir = dir_of(dir);
                    }
                    false
                };
                return Some(Area {
                    dir: at,
                    named: named || around(dir_of(at)),
                });
            }
            at = dir_of(at);
        }
        None
    }

    /// Which areas are only Rust and its support, given every source file of the project.
    pub(super) fn into_port<'a>(self, files: impl Iterator<Item = (&'a str, Lang)>) -> Port {
        let mut mixed = HashSet::new();
        if !self.crates.is_empty() {
            for (rel, lang) in files.filter(|(_, lang)| *lang != Lang::Rust) {
                if let Some(area) = self.of(dir_of(rel))
                    && !is_support(rel, lang, &area)
                {
                    mixed.insert(area.dir.to_string());
                }
            }
        }
        Port { areas: self, mixed }
    }
}

pub(super) struct Port {
    areas: Areas,
    /// Areas that also hold legacy code.
    mixed: HashSet<String>,
}

impl Port {
    /// Does this file, source or manifest, exist for the Rust side alone?
    pub(super) fn owns(&self, rel: &str) -> bool {
        !self.areas.crates.is_empty()
            && self
                .areas
                .of(dir_of(rel))
                .is_some_and(|area| !self.mixed.contains(area.dir))
    }

    pub(super) fn summary<'c>(&self, left_out: impl Iterator<Item = &'c str>) -> RustSide {
        let mut files = 0;
        let mut dirs = BTreeSet::new();
        for rel in left_out {
            files += 1;
            if let Some(area) = self.areas.of(dir_of(rel)) {
                dirs.insert(area.dir.to_string());
            }
        }
        RustSide {
            files,
            dirs: dirs.into_iter().collect(),
        }
    }
}

/// `app-rs`, `rust_core`; not `c-to-rust`, which has both sides in it.
fn is_rust_name(name: &str) -> bool {
    let words: Vec<&str> = name.split(['-', '_']).collect();
    let rust = |word: Option<&&str>| matches!(word, Some(&("rust" | "rs")));
    (rust(words.first()) || rust(words.last())) && !words.contains(&"to")
}

fn is_support(rel: &str, lang: Lang, area: &Area) -> bool {
    let inside = rel[area.dir.len()..].trim_start_matches('/');
    let file = inside.rsplit('/').next().unwrap_or(inside);
    let within = |names: &[&str]| dir_of(inside).split('/').any(|d| names.contains(&d));
    if within(LEGACY_DIRS) {
        return false;
    }
    let stem = file.split('.').next().unwrap_or(file);
    if lang::is_test_path(inside)
        || classify::is_aux_path(inside)
        || classify::is_build_file(inside)
        || within(HELPER_DIRS)
        || (lang == Lang::Shell && HELPER_SCRIPTS.contains(&stem))
    {
        return true;
    }
    let script = matches!(lang.family(), Family::Dynamic | Family::Script);
    // `__init__.py` makes a package: something imports it.
    let header = file.ends_with(".h") || file.ends_with(".hpp");
    area.named && ((script && file != "__init__.py") || header)
}
