//! `cargo riir audit`: is this Rust, or C wearing a crab costume?
//!
//! A fast, dependency-free heuristic over the source text. It complements
//! (never replaces) clippy, Miri and code review.

use crate::diff::collect_inputs;
use anyhow::{Context, Result, bail};
use regex::Regex;
use serde::Serialize;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

mod carried;
mod corpus;
mod declared;
mod gap_report;
mod gates;
mod original;
mod pieces;
mod processes;
mod regions;
mod runtimes;
mod source;
mod test_code;

pub use corpus::{Answer, CorpusReport};
pub use declared::{Declared, Runs, Started};
pub use gates::{RealPort, blind_spot_fix, print};
pub use original::{Kind, OriginalReport, Piece};
use processes::Names;
pub use runtimes::Runtime;
use source::ffi_lines;
pub use source::strip_comments_and_strings;
use test_code::{Source, named_as_test, only_for_tests};

#[derive(Debug, Clone, Copy, Default, Serialize, PartialEq, Eq)]
pub struct Counts {
    pub unsafe_kw: usize,
    pub static_mut: usize,
    pub transmute: usize,
    pub raw_pointers: usize,
    pub libc_calls: usize,
    pub unwrap_expect: usize,
    pub clones: usize,
    pub numeric_casts: usize,
    pub panics_todos: usize,
    pub rc_refcell: usize,
}

impl Counts {
    fn add(&mut self, o: &Counts) {
        self.unsafe_kw += o.unsafe_kw;
        self.static_mut += o.static_mut;
        self.transmute += o.transmute;
        self.raw_pointers += o.raw_pointers;
        self.libc_calls += o.libc_calls;
        self.unwrap_expect += o.unwrap_expect;
        self.clones += o.clones;
        self.numeric_casts += o.numeric_casts;
        self.panics_todos += o.panics_todos;
        self.rc_refcell += o.rc_refcell;
    }

    fn total(&self) -> usize {
        self.unsafe_kw
            + self.static_mut
            + self.transmute
            + self.raw_pointers
            + self.libc_calls
            + self.unwrap_expect
            + self.clones
            + self.numeric_casts
            + self.panics_todos
            + self.rc_refcell
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct FileAudit {
    pub path: String,
    pub code_lines: usize,
    /// Declares `extern "C"` / `no_mangle`: unsafe here is expected and weighed less.
    pub ffi_boundary: bool,
    pub unsafe_at_boundary: usize,
    /// Lines that start another process.
    pub spawns: Vec<usize>,
    pub counts: Counts,
    pub weight: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct AuditReport {
    pub files: usize,
    pub code_lines: usize,
    pub test_files_skipped: usize,
    pub counts: Counts,
    /// `unsafe` occurrences outside `extern` / `no_mangle` items.
    pub unsafe_outside_ffi: usize,
    /// `file:line` of the code that starts another process. It does not lower the score: many
    /// programs have to. But a port that runs the original passes every parity check.
    pub spawns: Vec<String>,
    /// Of those, the ones that start a program the contract declares, when it declares any.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub declared: Option<Declared>,
    pub score: u8,
    pub grade: String,
    pub advice: Vec<String>,
    pub worst: Vec<FileAudit>,
    /// Dependencies that can run code that is not Rust. Like `spawns`, they do not lower the score.
    pub runtimes: Vec<Runtime>,
    /// The `Cargo.toml` files read to find them.
    pub manifests: usize,
    /// Files and directories of the port that nobody could read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unreadable: Vec<String>,
    /// What the port shares with the corpus of `riir.toml` or of `--corpus`.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub corpus: Option<CorpusReport>,
    /// What the port shares with the original, when it was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub original: Option<OriginalReport>,
    /// What the port brings in and could not be compared.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub not_compared: Vec<String>,
    /// What is left undone: certain gaps first, then the ones to read. Neither lowers the score.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub gaps: Vec<crate::gaps::Gap>,
}

/// What to compare the port with.
#[derive(Debug, Clone, Default)]
pub struct Options {
    /// The program it replaces.
    pub original: Option<PathBuf>,
    /// Files or directories to add to the corpus of the contract, such as expected outputs.
    pub corpus: Vec<PathBuf>,
    /// Read hidden and ignored files too, and the files that `include!` and `#[path]` pull in:
    /// what a verdict leans on cannot be left out because a `.gitignore` or a dot says so.
    pub everything: bool,
    /// The programs the port may start.
    pub runs: Runs,
}

static RE_UNSAFE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bunsafe\b").unwrap());
static RE_STATIC_MUT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bstatic\s+mut\b").unwrap());
static RE_TRANSMUTE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\btransmute(?:_copy)?\s*(?:\(|::\s*<)").unwrap());
/// `Regex::new("literal").unwrap()` can't fail at runtime once `clippy::invalid_regex` passes.
static RE_LITERAL_REGEX: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r##"Regex::new\(\s*r?#*""##).unwrap());
static RE_RAW_PTR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\*(?:mut|const)\s").unwrap());
static RE_LIBC: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\blibc::").unwrap());
static RE_UNWRAP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\.(?:unwrap\(\s*\)|expect\()").unwrap());
static RE_CLONE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\.clone\(\s*\)").unwrap());
static RE_CAST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bas\s+(?:u8|u16|u32|u64|u128|usize|i8|i16|i32|i64|i128|isize|f32|f64)\b").unwrap()
});
static RE_PANIC: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:panic|todo|unimplemented)!").unwrap());
static RE_RC_REFCELL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:Rc|Arc)<\s*(?:RefCell|Mutex|RwLock)<").unwrap());
/// A build script runs git or a compiler as a matter of course, and does not ship. It sits next to
/// `Cargo.toml`: a `build.rs` under `src/` is a module like any other.
fn is_build_script(path: &str) -> bool {
    let mut parts = path.rsplit('/');
    parts.next() == Some("build.rs") && parts.all(|dir| dir != "src")
}

static RE_PULLED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:\binclude(?:_str)?!\s*\(\s*|#\[\s*path\s*=\s*)"([^"]+)""#).unwrap()
});

/// The text files that Rust source pulls in by name (`include!`, `include_str!`, `#[path]`): code
/// that is not in a `.rs` file is still code of the port. Files that are not text are left out.
fn pulled_in(file: &Path, root: &Path, src: &str, out: &mut Vec<(PathBuf, String)>) {
    let Some(dir) = file.parent() else {
        return;
    };
    for c in RE_PULLED.captures_iter(src) {
        let target = dir.join(&c[1]);
        let Ok(real) = target.canonicalize() else {
            continue;
        };
        let small = real.metadata().is_ok_and(|m| m.len() < 1 << 20);
        let wanted = real.starts_with(root) && small && real.extension().is_none_or(|e| e != "rs");
        if wanted && let Ok(text) = std::fs::read_to_string(&real) {
            out.push((real, text));
        }
    }
}

/// Audit one Rust source file. Code that only builds for tests is skipped.
pub fn audit_source(path: &str, src: &str) -> FileAudit {
    let file = Source::new(path.to_string(), src);
    audit_code(&file, &Names::default())
}

fn audit_code(file: &Source, project: &Names) -> FileAudit {
    let code = &file.code;
    let ffi = ffi_lines(code);
    let (mut counts, mut at_boundary) = (Counts::default(), Counts::default());
    let mut code_lines = 0;
    for (number, line) in code.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        code_lines += 1;
        let n = |re: &Regex| re.find_iter(line).count();
        let found = Counts {
            unsafe_kw: n(&RE_UNSAFE),
            static_mut: n(&RE_STATIC_MUT),
            transmute: n(&RE_TRANSMUTE),
            raw_pointers: n(&RE_RAW_PTR),
            libc_calls: n(&RE_LIBC),
            unwrap_expect: if RE_LITERAL_REGEX.is_match(line) {
                0
            } else {
                n(&RE_UNWRAP)
            },
            clones: n(&RE_CLONE),
            numeric_casts: n(&RE_CAST),
            panics_todos: n(&RE_PANIC),
            rc_refcell: n(&RE_RC_REFCELL),
        };
        counts.add(&found);
        if ffi.contains(&number) {
            at_boundary.add(&found);
        }
    }
    let weight = penalty_points(&counts, &at_boundary);
    let spawns = if is_build_script(&file.path) {
        Vec::new()
    } else {
        processes::spawns(code, project)
    };
    FileAudit {
        path: file.path.clone(),
        code_lines,
        ffi_boundary: !ffi.is_empty(),
        unsafe_at_boundary: at_boundary.unsafe_kw,
        spawns,
        counts,
        weight,
    }
}

/// Raw "badness" points for a set of counts (before normalising by size).
fn penalty_points(c: &Counts, at_boundary: &Counts) -> f64 {
    // Unsafe, raw pointers and libc inside FFI items are expected: they cost a quarter.
    let discounted = |all: usize, ffi: usize| all as f64 - 0.75 * ffi as f64;
    5.0 * discounted(c.unsafe_kw, at_boundary.unsafe_kw)
        + 10.0 * c.static_mut as f64
        + 8.0 * c.transmute as f64
        + 2.0 * discounted(c.raw_pointers, at_boundary.raw_pointers)
        + 1.0 * discounted(c.libc_calls, at_boundary.libc_calls)
        + 0.8 * c.unwrap_expect as f64
        + 0.3 * c.clones as f64
        + 0.2 * c.numeric_casts as f64
        + 1.0 * c.panics_todos as f64
        + 0.5 * c.rc_refcell as f64
}

pub fn grade(score: u8) -> &'static str {
    match score {
        90..=100 => "🦀 CERTIFIED CRAB",
        75..=89 => "🦀 MOSTLY OXIDIZED",
        50..=74 => "🟠 C WEARING A CRAB COSTUME",
        _ => "☢️ C WITH EXTRA STEPS",
    }
}

pub fn audit(root: &Path) -> Result<AuditReport> {
    audit_with(root, &Options::default())
}

/// What came out of comparing the port with the original and with the corpus.
#[derive(Default)]
struct Compared {
    original: Option<OriginalReport>,
    corpus: Option<CorpusReport>,
    not_compared: Vec<String>,
}

fn compare(root: &Path, options: &Options, sources: &[Source]) -> Result<Compared> {
    let mut compared = Compared::default();
    // A contract that cannot be read does not stop an audit that never needed one.
    let mut no_contract = None;
    let mut corpus = corpus::of_contract(root).unwrap_or_else(|e| {
        let why = format!("{e:#}");
        compared.not_compared.push(why.clone());
        no_contract = Some(why);
        Vec::new()
    });
    if !options.corpus.is_empty() {
        corpus.extend(collect_inputs(&options.corpus)?);
    }
    if corpus.is_empty() && options.original.is_none() {
        return Ok(compared);
    }
    let port = carried::collect(root, sources);
    let original = options.original.as_deref();
    if let Some(dir) = original {
        compared.original = Some(original::compare(dir, root, &port)?);
    }
    if !corpus.is_empty() {
        let mut report = corpus::compare(root, &corpus, &port, original);
        report.unreadable.extend(no_contract);
        compared.corpus = Some(report);
    }
    compared.not_compared.extend(port.not_read);
    Ok(compared)
}

/// Gaps in the code of the port. The original, when given, tells which bodies are too short.
fn undone(root: &Path, options: &Options) -> Vec<crate::gaps::Gap> {
    let originals = options
        .original
        .as_deref()
        .map(crate::gaps::Originals::read);
    crate::gaps::scan(root, originals.as_ref()).gaps
}

pub fn audit_with(root: &Path, options: &Options) -> Result<AuditReport> {
    let root = root
        .canonicalize()
        .with_context(|| format!("cannot open {}", root.display()))?;
    let mut builder = ignore::WalkBuilder::new(&root);
    builder.hidden(true).require_git(false).parents(false);
    if options.everything {
        builder.standard_filters(false);
    }
    let everything = options.everything;
    builder.filter_entry(move |e| {
        if everything && e.file_name() == ".git" {
            return false;
        }
        let build_output = e.file_type().is_some_and(|t| t.is_dir())
            && e.file_name() == "target"
            && (e.path().join("CACHEDIR.TAG").exists()
                || e.path().with_file_name("Cargo.toml").exists());
        !build_output
    });

    let mut sources = Vec::new();
    let mut included: Vec<(PathBuf, String)> = Vec::new();
    let mut runtimes = Vec::new();
    let mut manifests = 0;
    let mut unreadable = Vec::new();
    for entry in builder.build() {
        let entry = match entry {
            Ok(entry) => entry,
            Err(e) => {
                unreadable.push(e.to_string());
                continue;
            }
        };
        let path = entry.path();
        let is_manifest = entry.file_name() == "Cargo.toml";
        let is_rust = path.extension().and_then(|e| e.to_str()) == Some("rs");
        if !entry.file_type().is_some_and(|t| t.is_file()) || !(is_rust || is_manifest) {
            continue;
        }
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        let Ok(src) = std::fs::read_to_string(path) else {
            unreadable.push(rel);
            continue;
        };
        if is_rust {
            if options.everything {
                pulled_in(path, &root, &src, &mut included);
            }
            sources.push(Source::new(rel, &src));
        } else if !named_as_test(&rel) {
            match runtimes::in_manifest(&rel, &src) {
                Some(found) => {
                    manifests += 1;
                    runtimes.extend(found);
                }
                None => unreadable.push(rel),
            }
        }
    }
    for (path, text) in included {
        let rel = path.strip_prefix(&root).unwrap_or(&path);
        let rel = rel.to_string_lossy().replace('\\', "/");
        if !sources.iter().any(|s| s.path == rel) {
            sources.push(Source::new(rel, &text));
        }
    }
    let read = sources.len();
    let mut tests = only_for_tests(&sources).into_iter();
    sources.retain(|_| !tests.next().unwrap_or(false));
    let skipped = read - sources.len();
    let project = Names::of_project(sources.iter().map(|s| s.code.as_str()));
    let files: Vec<FileAudit> = sources.iter().map(|s| audit_code(s, &project)).collect();

    let declared = (!options.runs.programs.is_empty()).then(|| {
        let shipped: Vec<&Source> = sources
            .iter()
            .filter(|s| !is_build_script(&s.path))
            .collect();
        declared::judge(
            &root,
            options.original.as_deref(),
            &options.runs,
            &shipped,
            &project,
        )
    });

    if files.is_empty() {
        bail!("no Rust files to audit under {}", root.display());
    }
    runtimes.sort();
    let compared = compare(&root, options, &sources)?;
    let audited = files.len();
    let mut counts = Counts::default();
    let mut points = 0.0;
    let mut code_lines = 0;
    let mut unsafe_outside_ffi = 0;
    let mut spawns = Vec::new();
    for f in &files {
        spawns.extend(f.spawns.iter().map(|line| format!("{}:{line}", f.path)));
        counts.add(&f.counts);
        points += f.weight;
        code_lines += f.code_lines;
        unsafe_outside_ffi += f.counts.unsafe_kw - f.unsafe_at_boundary;
    }
    spawns.sort();
    let kloc = (code_lines as f64 / 1000.0).max(0.2);
    let density = points / kloc;
    // 0 points/kLOC = 100. ~40 points per kLOC (e.g. 8 unsafe per 1k lines) ≈ 50.
    let score = (100.0 * (-density / 58.0).exp()).round().clamp(0.0, 100.0) as u8;

    let per_k = |n: usize| n as f64 / kloc;
    let mut advice = Vec::new();
    if unsafe_outside_ffi > 0 {
        advice.push(format!(
            "{unsafe_outside_ffi} `unsafe` outside FFI items: wrap them in safe APIs at the boundary and document each block with `// SAFETY:` (clippy::undocumented_unsafe_blocks)."
        ));
    }
    if counts.static_mut > 0 {
        advice.push("`static mut`: use OnceLock/LazyLock, atomics or a Mutex (references to static mut are denied by default in edition 2024).".to_string());
    }
    if counts.transmute > 0 {
        advice.push(
            "`transmute`: prefer from_ne_bytes/to_bits, `bytemuck` or `zerocopy`.".to_string(),
        );
    }
    if per_k(counts.raw_pointers + counts.libc_calls) > 2.0 {
        advice.push("Raw pointers and `libc::` beyond the boundary smell like transliterated C (c2rust-style): use references, slices, Box/Vec and std APIs.".to_string());
    }
    if per_k(counts.unwrap_expect) > 5.0 {
        advice.push("Many `unwrap()/expect()` in non-test code: return errors with `?` and a `thiserror`/`anyhow` error type.".to_string());
    }
    if per_k(counts.clones) > 10.0 {
        advice.push(
            "Lots of `.clone()`: borrow (`&T`, `&str`, `Cow`) or restructure ownership."
                .to_string(),
        );
    }
    if per_k(counts.numeric_casts) > 10.0 {
        advice.push(
            "Many `as` casts: prefer From/TryFrom (clippy::cast_possible_truncation).".to_string(),
        );
    }
    if counts.panics_todos > 0 {
        advice.push(
            "`panic!/todo!/unimplemented!` in non-test code: finish it or return an error."
                .to_string(),
        );
    }
    if per_k(counts.rc_refcell) > 3.0 {
        advice.push("Many `Rc<RefCell<…>>`/`Arc<Mutex<…>>`: consider ownership trees, indices/arenas (`slotmap`) or message passing.".to_string());
    }
    if !spawns.is_empty() {
        const SHOWN: usize = 5;
        let more = spawns.len().saturating_sub(SHOWN);
        advice.push(format!(
            "{} place(s) start another process ({}{}). In a port, check that none runs the original: it would pass every parity check. `--max-spawns` gates it.",
            spawns.len(),
            spawns[..spawns.len().min(SHOWN)].join(", "),
            if more > 0 { format!(", {more} more") } else { String::new() }
        ));
    }
    if !runtimes.is_empty() {
        const SHOWN: usize = 5;
        let shown = runtimes.iter().take(SHOWN);
        let mut names: Vec<String> = shown
            .map(|r| format!("{} ({}, {})", r.name, r.manifest, r.runs))
            .collect();
        if runtimes.len() > SHOWN {
            names.push(format!("{} more", runtimes.len() - SHOWN));
        }
        advice.push(format!(
            "{} dependencies can run code that is not Rust: {}. In a port, check that none runs the original. `--max-runtimes` gates it.",
            runtimes.len(),
            names.join("; ")
        ));
    }
    advice.push("Next: `cargo clippy --all-targets -- -W clippy::pedantic`, `cargo +nightly miri test` for FFI code, `cargo fuzz` for parsers.".to_string());

    let mut worst: Vec<FileAudit> = files.into_iter().filter(|f| f.counts.total() > 0).collect();
    worst.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    worst.truncate(15);

    Ok(AuditReport {
        files: audited,
        code_lines,
        test_files_skipped: skipped,
        counts,
        unsafe_outside_ffi,
        spawns,
        declared,
        score,
        grade: grade(score).to_string(),
        advice,
        worst,
        runtimes,
        manifests,
        unreadable,
        corpus: compared.corpus,
        original: compared.original,
        not_compared: compared.not_compared,
        gaps: undone(&root, options),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_smells_and_skips_tests() {
        let src = r#"
use std::mem;
static mut COUNTER: u32 = 0;
pub fn f(p: *mut u8) -> u8 {
    let v = vec![1u8].clone();
    let x = unsafe { *p } as u32;
    unsafe { COUNTER += 1 };
    v.first().copied().unwrap() + x as u8
}
#[cfg(test)]
mod tests { fn t() { None::<u8>.unwrap(); } }
"#;
        let f = audit_source("src/lib.rs", src);
        assert_eq!(f.counts.unsafe_kw, 2);
        assert_eq!(f.counts.static_mut, 1);
        assert_eq!(f.counts.raw_pointers, 1);
        assert_eq!(f.counts.clones, 1);
        assert_eq!(f.counts.unwrap_expect, 1);
        assert_eq!(f.counts.numeric_casts, 2);
        assert!(!f.ffi_boundary);
    }

    #[test]
    fn ffi_files_are_weighed_less() {
        let src =
            "#[unsafe(no_mangle)]\npub extern \"C\" fn f(p: *const u8) -> u8 { unsafe { *p } }\n";
        let ffi = audit_source("src/ffi.rs", src);
        let plain = audit_source(
            "src/x.rs",
            "pub fn f(p: *const u8) -> u8 { unsafe { *p } }\n",
        );
        assert!(ffi.ffi_boundary);
        assert!(ffi.weight < plain.weight);
    }

    #[test]
    fn no_false_positives_from_names_strings_or_literal_regexes() {
        let src = r##"
struct Counts { transmute: usize }
fn f(c: &Counts) -> usize { c.transmute }
static RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"extern\s+"C"|no_mangle"#).unwrap());
fn g() -> &'static str { "unsafe { transmute(x) } extern \"C\"" }
"##;
        let f = audit_source("src/a.rs", src);
        assert_eq!(f.counts.transmute, 0);
        assert_eq!(f.counts.unsafe_kw, 0);
        assert_eq!(f.counts.unwrap_expect, 0);
        assert!(!f.ffi_boundary);
        let t = audit_source(
            "src/b.rs",
            "fn h(x: u32) -> f32 { unsafe { std::mem::transmute::<u32, f32>(x) } }\n",
        );
        assert_eq!(t.counts.transmute, 1);
    }

    #[test]
    fn code_after_a_test_item_is_still_audited() {
        let src = "#[cfg(test)]\nuse std::fmt;\n#[cfg(test)]\nmod t { fn a() { x.unwrap(); } }\nfn f(p: *const u8) -> u8 { unsafe { *p } }\n";
        let f = audit_source("src/a.rs", src);
        assert_eq!(f.counts.unsafe_kw, 1);
        assert_eq!(f.counts.unwrap_expect, 0);
    }

    #[test]
    fn one_extern_item_does_not_excuse_the_whole_file() {
        let src = "#[unsafe(no_mangle)]\npub extern \"C\" fn dummy() {}\nfn f(p: *const u8) -> u8 {\n    unsafe { *p }\n}\n";
        let f = audit_source("src/a.rs", src);
        assert!(f.ffi_boundary);
        assert_eq!(f.counts.unsafe_kw - f.unsafe_at_boundary, 1);
    }

    #[test]
    fn taking_a_c_callback_does_not_make_a_function_ffi() {
        let src = "pub fn register(cb: extern \"C\" fn(i32, fn(u8) -> u8), p: *mut u8) {\n    unsafe { *p = 1 };\n    cb(1);\n}\npub type Hook = unsafe extern \"C\" fn(*mut u8);\npub struct Api {\n    pub free: Option<unsafe extern \"C\" fn(*mut u8)>,\n}\npub unsafe extern \"C\" fn real(p: *mut u8) {\n    unsafe { *p = 1 }\n}\n";
        let f = audit_source("src/a.rs", src);
        assert_eq!(f.counts.unsafe_kw, 5);
        // Only the block in `register`: the types and the exported function are the boundary.
        assert_eq!(f.counts.unsafe_kw - f.unsafe_at_boundary, 1);
    }

    #[test]
    fn grades() {
        assert_eq!(grade(100), "🦀 CERTIFIED CRAB");
        assert_eq!(grade(10), "☢️ C WITH EXTRA STEPS");
    }
}
