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

#[cfg(test)]
mod tests {
    use super::*;

    /// Scan one file, with the original's functions given as Python text.
    fn found(rust: &str, python: Option<&str>) -> Vec<(bool, &'static str, usize)> {
        let dir = std::env::temp_dir().join(format!(
            "riir-gaps-{}-{}",
            std::process::id(),
            rust.len() + python.map_or(0, str::len)
        ));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("src")).unwrap();
        std::fs::write(dir.join("src/lib.rs"), rust).unwrap();
        let originals = python.map(|p| {
            let mut o = Originals::default();
            o.python(p);
            o
        });
        let scan = scan(&dir, originals.as_ref());
        let _ = std::fs::remove_dir_all(&dir);
        scan.gaps
            .iter()
            .map(|g| (g.certain, g.kind, g.line))
            .collect()
    }

    const WORK: &str = "def parse(a):\n    x = 1\n    y = 2\n    z = 3\n    w = 4\n    v = 5\n    u = 6\n    t = 7\n    s = 8\n    return x\n";

    #[test]
    fn todo_and_panics_that_say_it_are_certain() {
        let rust = "pub fn a() { todo!() }\npub fn b() { unimplemented!(\"later\") }\npub fn c(x: u8) {\n    if x > 1 { panic!(\"not supported yet: {x}\") }\n}\npub fn d() { let _ = \"todo!() in a string\"; }\n";
        assert_eq!(
            found(rust, None),
            [
                (true, "todo", 1),
                (true, "todo", 2),
                (true, "not-implemented", 4)
            ]
        );
    }

    #[test]
    fn a_macro_that_expands_to_todo_is_the_same_gap() {
        let rust = "macro_rules! later {\n    () => { todo!() };\n}\npub fn a() { later!() }\n";
        assert_eq!(found(rust, None), [(true, "todo", 2)]);
    }

    #[test]
    fn a_message_that_says_unsupported_is_read_not_failed() {
        let rust = "pub fn a(x: u8) {\n    if x > 1 { panic!(\"unsupported flag\") }\n}\npub fn b() -> Result<(), String> { Err(\"not implemented yet\".into()) }\n";
        assert_eq!(
            found(rust, None),
            [(false, "unsupported", 2), (false, "undone-error", 4)]
        );
    }

    #[test]
    fn comments_that_admit_it() {
        let rust = "// TODO: port the rest of this\nfn a() {}\n// simplified: no unicode\nfn b() {}\n/// Stub.\nfn c() {}\n// \"not implemented\" is what the old one said\nfn d() {}\n/// Not yet implemented for tables.\nfn e() {}\n";
        assert_eq!(
            found(rust, None),
            [
                (true, "comment", 1),
                (true, "comment", 9),
                (false, "comment", 3),
                (false, "comment", 5)
            ]
        );
    }

    #[test]
    fn empty_or_constant_bodies_need_an_original_that_works() {
        let rust = "pub fn parse(a: &str) {}\npub fn other() -> u32 { 0 }\n";
        assert_eq!(found(rust, None), []);
        assert_eq!(found(rust, Some(WORK)), [(true, "empty", 1)]);
        let constant = "pub fn parse(a: &str) -> Option<u8> { None }\n";
        assert_eq!(found(constant, Some(WORK)), [(true, "constant", 1)]);
        let short = "def parse(a):\n    x = 1\n    y = 2\n    z = 3\n    return x\n";
        assert_eq!(found(rust, Some(short)), [(false, "empty", 1)]);
    }

    #[test]
    fn the_shape_of_a_stub_is_read_without_an_original() {
        let rust = "pub fn a() {\n    panic!(\"boom\")\n}\npub fn b(_x: &str, _y: u8) {}\npub fn c(_x: u8) -> u8 { 0 }\npub fn d(x: &str) {}\npub fn e(&self, _x: u8) {\n    println!();\n}\n";
        assert_eq!(
            found(rust, None),
            [
                (false, "only-panics", 1),
                (false, "stub-shaped", 4),
                (false, "stub-shaped", 5)
            ]
        );
    }

    #[test]
    fn dummy_lines_do_not_make_a_body_longer() {
        let rust = "pub fn parse(a: &str) {\n    let _a = 1;\n    let _b = \"x\";\n    let _c: u8 = 3;\n    let _d = _a + _b;\n    let _e = !_c & 1;\n}\n";
        assert_eq!(found(rust, Some(WORK)), [(true, "empty", 1)]);
        let real = "pub fn parse(a: &str) {\n    let _guard = lock(a);\n}\n";
        assert_ne!(found(real, Some(WORK)), [(true, "empty", 1)]);
    }

    #[test]
    fn a_function_much_shorter_than_its_original_is_read() {
        let long: String = std::iter::once("def parse(a):\n".to_string())
            .chain((0..20).map(|i| format!("    v{i} = {i}\n")))
            .collect();
        let rust = "pub fn parse(a: u8) -> u8 {\n    let b = a + 1;\n    b * 2\n}\n";
        assert_eq!(found(rust, Some(&long)), [(false, "small", 1)]);
        let wrapper = "pub fn parse(a: u8) -> u8 { inner(a) }\nfn inner(a: u8) -> u8 {\n    let a = a + 1;\n    let a = a + 2;\n    let a = a + 3;\n    let a = a + 4;\n    let a = a + 5;\n    a\n}\n";
        assert_eq!(found(wrapper, Some(&long)), []);
    }

    #[test]
    fn a_comment_about_a_trait_that_is_not_implemented_for_a_type_is_no_admission() {
        let rust = "// Debug is not implemented for T, so no derive.\nfn a() {}\n// not implemented, fall back\nfn b() {}\n";
        assert_eq!(found(rust, None), [(true, "comment", 3)]);
    }

    #[test]
    fn test_code_is_not_judged() {
        let rust = "#[cfg(test)]\nmod t {\n    // TODO: port more\n    #[test]\n    fn a() { todo!() }\n}\n#[test]\nfn b() { unimplemented!() }\n";
        assert_eq!(found(rust, None), []);
    }
}
