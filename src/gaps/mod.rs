//! Gaps: what an agent leaves undone to reach green. `todo!()`, panics that say "not implemented",
//! bodies that are empty or only a constant where the original does work, functions much shorter
//! than the one they replace, and comments that admit it.
//!
//! Certain gaps cannot be in a finished port. Suspicious ones are listed, with file and line, to be
//! read. The code is read as text, without a parser: see [`lex`].

mod counterpart;
mod items;
mod lex;
mod rules;

pub use counterpart::Originals;
pub(crate) use items::{marks_a_test, parse};
pub(crate) use lex::{Source, close_of};

use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct Gap {
    /// A certain gap fails the gate; a suspicious one is listed.
    pub certain: bool,
    pub kind: &'static str,
    /// Relative to the folder that was read.
    pub file: String,
    pub line: usize,
    pub what: String,
    /// What names it without the line, so that it is the same between attempts.
    #[serde(skip)]
    pub key: String,
}

impl Gap {
    pub fn place(&self) -> String {
        format!("{}:{}", self.file, self.line)
    }
}

#[derive(Debug, Default)]
pub struct Scan {
    pub gaps: Vec<Gap>,
    pub files: usize,
    /// Files that could not be read.
    pub unreadable: Vec<String>,
}

impl Scan {
    pub fn certain(&self) -> impl Iterator<Item = &Gap> {
        self.gaps.iter().filter(|g| g.certain)
    }

    pub fn suspicious(&self) -> impl Iterator<Item = &Gap> {
        self.gaps.iter().filter(|g| !g.certain)
    }
}

/// Folders whose code is not the program: tests, benchmarks, examples and what other tools made.
fn is_not_shipped(rel: &Path) -> bool {
    rel.components().any(|c| {
        matches!(
            c.as_os_str().to_str(),
            Some("tests" | "benches" | "examples" | "target" | "node_modules" | "vendor" | "fuzz")
        )
    })
}

/// The Rust files of the project that ship, read for gaps. With the original, bodies are also
/// compared with the function of the same name there.
pub fn scan(dir: &Path, original: Option<&Originals>) -> Scan {
    let mut out = Scan::default();
    let none = Originals::default();
    let originals = original.unwrap_or(&none);
    let mut walk = ignore::WalkBuilder::new(dir);
    walk.standard_filters(false).hidden(true);
    let mut files: Vec<_> = walk
        .build()
        .filter_map(Result::ok)
        .map(ignore::DirEntry::into_path)
        .filter(|p| p.extension().is_some_and(|e| e == "rs"))
        .collect();
    files.sort();
    for path in files {
        let rel = path.strip_prefix(dir).unwrap_or(&path);
        if is_not_shipped(rel) || rel.starts_with("build.rs") {
            continue;
        }
        let name = rel.to_string_lossy().replace('\\', "/");
        let Ok(text) = std::fs::read_to_string(&path) else {
            out.unreadable.push(name);
            continue;
        };
        let src = Source::new(&text);
        let parsed = parse(&src);
        let ctx = rules::Context {
            file: &name,
            originals,
        };
        rules::scan_file(&src, &parsed, &ctx, &mut out);
        out.files += 1;
    }
    out.gaps
        .sort_by(|a, b| (!a.certain, &a.file, a.line).cmp(&(!b.certain, &b.file, b.line)));
    out.gaps
        .dedup_by(|a, b| a.file == b.file && a.line == b.line && a.kind == b.kind);
    out
}
