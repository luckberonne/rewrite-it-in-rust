//! `cargo riir audit`: is this Rust, or C wearing a crab costume?
//!
//! A fast, dependency-free heuristic over the source text. It complements
//! (never replaces) clippy, Miri and code review.

use anyhow::{Context, Result, bail};
use regex::Regex;
use serde::Serialize;
use std::collections::HashSet;
use std::path::Path;
use std::sync::LazyLock;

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
    pub score: u8,
    pub grade: String,
    pub advice: Vec<String>,
    pub worst: Vec<FileAudit>,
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
/// `Command` from `std::process`, `tokio::process`, `async_process`… or all of `process::*`.
/// `clap::Command` starts nothing.
static RE_PROCESS_COMMAND: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:\b|_)process::(?:(?:\{[^}]*\b)?Command\b|\*)").unwrap());
static RE_COMMAND_NEW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\bCommand::new\s*\(").unwrap());
static RE_SPAWN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bcmd!\s*\(|\blibc::(?:system|popen|posix_spawnp?|exec[lv]\w*)\b").unwrap()
});
static RE_RC_REFCELL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:Rc|Arc)<\s*(?:RefCell|Mutex|RwLock)<").unwrap());
/// Runs on stripped code, where the ABI string `"C"` has been blanked to `" "`. With the group, it
/// is a function pointer type (`extern "C" fn(i32)`), not an item: those have a name after `fn`.
static RE_FFI: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bextern\s+"[^"]*"(\s*fn\s*\()?|\bno_mangle\b"#).unwrap());

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

/// Replace comments and the contents of string/char literals with spaces,
/// keeping newlines so line numbers survive.
pub fn strip_comments_and_strings(src: &str) -> String {
    let s: Vec<char> = src.chars().collect();
    let mut out = String::with_capacity(src.len());
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        let next = s.get(i + 1).copied();
        // Line comment
        if c == '/' && next == Some('/') {
            while i < s.len() && s[i] != '\n' {
                i += 1;
            }
            continue;
        }
        // Block comment (nestable)
        if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < s.len() {
                if s[i] == '/' && s.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if s[i] == '*' && s.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    out.push(blank(s[i]));
                    i += 1;
                }
            }
            continue;
        }
        // Raw strings: r"..", r#".."#, br"..", cr".."
        if c == 'r' {
            let prev = if i > 0 { Some(s[i - 1]) } else { None };
            let prev2 = if i > 1 { Some(s[i - 2]) } else { None };
            let prefix_ok = match prev {
                None => true,
                Some('b' | 'c') => !prev2.is_some_and(is_ident),
                Some(p) => !is_ident(p),
            };
            let mut j = i + 1;
            while j < s.len() && s[j] == '#' {
                j += 1;
            }
            if prefix_ok && j < s.len() && s[j] == '"' {
                let hashes = j - i - 1;
                out.extend(&s[i..=j]);
                i = j + 1;
                while i < s.len() {
                    if s[i] == '"' && (0..hashes).all(|h| s.get(i + 1 + h) == Some(&'#')) {
                        out.push('"');
                        for _ in 0..hashes {
                            out.push('#');
                        }
                        i += 1 + hashes;
                        break;
                    }
                    out.push(blank(s[i]));
                    i += 1;
                }
                continue;
            }
        }
        // Normal strings
        if c == '"' {
            out.push('"');
            i += 1;
            while i < s.len() {
                if s[i] == '\\' {
                    out.push(' ');
                    if let Some(&e) = s.get(i + 1) {
                        out.push(blank(e));
                    }
                    i += 2;
                    continue;
                }
                if s[i] == '"' {
                    out.push('"');
                    i += 1;
                    break;
                }
                out.push(blank(s[i]));
                i += 1;
            }
            continue;
        }
        // Char literals vs lifetimes
        if c == '\'' {
            if next == Some('\\') {
                // '\n', '\x7f', '\u{1F980}'
                let mut j = i + 3;
                while j < s.len() && s[j] != '\'' && j - i < 12 {
                    j += 1;
                }
                if s.get(j) == Some(&'\'') {
                    for _ in i..=j {
                        out.push(' ');
                    }
                    i = j + 1;
                    continue;
                }
            } else if s.get(i + 2) == Some(&'\'') {
                out.push_str("   ");
                i += 3;
                continue;
            }
        }
        out.push(c);
        i += 1;
    }
    out
}

/// End (exclusive) of the item starting at `from`: its closing brace, or the `;` if it has no body.
fn item_end(code: &[u8], from: usize) -> usize {
    let (mut nesting, mut braces) = (0usize, 0usize);
    for (i, b) in code.iter().enumerate().skip(from) {
        match b {
            b'(' | b'[' => nesting += 1,
            b')' | b']' => nesting = nesting.saturating_sub(1),
            b'{' => braces += 1,
            b'}' => {
                braces = braces.saturating_sub(1);
                if braces == 0 {
                    return i + 1;
                }
            }
            b';' if braces == 0 && nesting == 0 => return i + 1,
            _ => {}
        }
    }
    code.len()
}

/// Blank out every `#[cfg(test)]` item, keeping line numbers, so code after it is still audited.
fn blank_test_items(stripped: &str) -> String {
    if stripped.contains("#![cfg(test)]") {
        return String::new();
    }
    const ATTR: &str = "#[cfg(test)]";
    let mut code = stripped.as_bytes().to_vec();
    let mut from = 0;
    while let Some(found) = stripped[from..].find(ATTR) {
        let start = from + found;
        let end = item_end(&code, start + ATTR.len());
        for b in &mut code[start..end] {
            if *b != b'\n' {
                *b = b' ';
            }
        }
        from = start + ATTR.len();
    }
    String::from_utf8_lossy(&code).into_owned()
}

/// End (exclusive) of the parameter list whose `(` is just before `from`.
fn params_end(code: &[u8], from: usize) -> usize {
    let mut open = 1usize;
    for (i, b) in code.iter().enumerate().skip(from) {
        match b {
            b'(' => open += 1,
            b')' => open -= 1,
            _ => {}
        }
        if open == 0 {
            return i + 1;
        }
    }
    code.len()
}

/// Line numbers covered by `extern` items, `no_mangle` functions and `extern` function pointer
/// types. A type covers only itself: a function that takes a C callback is not an FFI function.
fn ffi_lines(code: &str) -> HashSet<usize> {
    // Newline offsets once, then a binary search per match: counting newlines from the start
    // for every match is quadratic on files with thousands of `no_mangle` functions.
    let newlines: Vec<usize> = code
        .bytes()
        .enumerate()
        .filter_map(|(i, b)| (b == b'\n').then_some(i))
        .collect();
    let line_of = |at: usize| newlines.partition_point(|&n| n < at);
    let mut lines = HashSet::new();
    for c in RE_FFI.captures_iter(code) {
        let Some(m) = c.get(0) else { continue };
        let end = if c.get(1).is_some() {
            params_end(code.as_bytes(), m.end())
        } else {
            item_end(code.as_bytes(), m.start())
        };
        lines.extend(line_of(m.start())..=line_of(end.saturating_sub(1)));
    }
    lines
}

/// A build script runs git or a compiler as a matter of course, and does not ship. It sits next to
/// `Cargo.toml`: a `build.rs` under `src/` is a module like any other.
fn is_build_script(path: &str) -> bool {
    let mut parts = path.rsplit('/');
    parts.next() == Some("build.rs") && parts.all(|dir| dir != "src")
}

/// Audit one Rust source file. `#[cfg(test)]` items are skipped.
pub fn audit_source(path: &str, src: &str) -> FileAudit {
    let code = blank_test_items(&strip_comments_and_strings(src));
    let ffi = ffi_lines(&code);
    let (mut counts, mut at_boundary) = (Counts::default(), Counts::default());
    let mut code_lines = 0;
    let mut spawns = Vec::new();
    let ships = !is_build_script(path);
    let has_command = RE_PROCESS_COMMAND.is_match(&code);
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
        if ships && (RE_SPAWN.is_match(line) || has_command && RE_COMMAND_NEW.is_match(line)) {
            spawns.push(number + 1);
        }
        if ffi.contains(&number) {
            at_boundary.add(&found);
        }
    }
    let weight = penalty_points(&counts, &at_boundary);
    FileAudit {
        path: path.to_string(),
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

fn is_test_file(rel: &str) -> bool {
    rel.split('/')
        .any(|seg| matches!(seg, "tests" | "benches" | "examples" | "fuzz"))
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
    let root = root
        .canonicalize()
        .with_context(|| format!("cannot open {}", root.display()))?;
    let mut builder = ignore::WalkBuilder::new(&root);
    builder.hidden(true).require_git(false).parents(false);
    builder.filter_entry(|e| {
        let build_output = e.file_type().is_some_and(|t| t.is_dir())
            && e.file_name() == "target"
            && (e.path().join("CACHEDIR.TAG").exists()
                || e.path().with_file_name("Cargo.toml").exists());
        !build_output
    });

    let mut files = Vec::new();
    let mut skipped = 0;
    for entry in builder.build().flatten() {
        let path = entry.path();
        if !entry.file_type().is_some_and(|t| t.is_file())
            || path.extension().and_then(|e| e.to_str()) != Some("rs")
        {
            continue;
        }
        let rel = path
            .strip_prefix(&root)
            .unwrap_or(path)
            .to_string_lossy()
            .replace('\\', "/");
        if is_test_file(&rel) {
            skipped += 1;
            continue;
        }
        let Ok(src) = std::fs::read_to_string(path) else {
            continue;
        };
        files.push(audit_source(&rel, &src));
    }

    if files.is_empty() {
        bail!("no Rust files to audit under {}", root.display());
    }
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
        score,
        grade: grade(score).to_string(),
        advice,
        worst,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ffi_lines_cover_each_item() {
        let code = "fn a() {}\n#[no_mangle]\npub extern \"C\" fn b() {\n    1;\n}\nfn c() {}\n";
        let mut lines: Vec<usize> = ffi_lines(code).into_iter().collect();
        lines.sort();
        assert_eq!(lines, [1, 2, 3, 4]);
    }

    #[test]
    fn many_ffi_functions_stay_fast() {
        let code = "#[no_mangle]\npub extern \"C\" fn f() { 1; }\n".repeat(10_000);
        let start = std::time::Instant::now();
        assert_eq!(ffi_lines(&code).len(), 20_000);
        assert!(
            start.elapsed() < std::time::Duration::from_secs(2),
            "{:?}",
            start.elapsed()
        );
    }

    #[test]
    fn strips_comments_and_literals() {
        let src = "let a = \"unsafe { }\"; // unsafe\n/* unsafe /* nested */ unsafe */ let c = '\"'; let r = r#\"unsafe\"#; fn f<'a>(x: &'a str) {}";
        let out = strip_comments_and_strings(src);
        assert!(!out.contains("unsafe"), "{out}");
        assert!(out.contains("fn f<'a>(x: &'a str)"), "{out}");
        assert_eq!(out.lines().count(), src.lines().count());
    }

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
    fn finds_code_that_starts_processes() {
        let lines = |path: &str, src: &str| audit_source(path, src).spawns;
        let port = "use std::process::{self, Command};\nfn main() {\n    Command::new(\"python3\").arg(\"legacy.py\");\n}\n#[cfg(test)]\nmod t { fn a() { Command::new(\"x\"); } }\n";
        assert_eq!(lines("src/main.rs", port), [3]);
        assert_eq!(lines("build.rs", port), [0usize; 0]);
        assert_eq!(lines("crates/a/build.rs", port), [0usize; 0]);
        assert_eq!(lines("src/build.rs", port), [3]);
        assert_eq!(
            lines(
                "src/a.rs",
                "fn f() { tokio::process::Command::new(p); }\nfn g() { cmd!(sh, \"ls\"); }\nfn h() { unsafe { libc::execvp(a, b) }; }"
            ),
            [1, 2, 3]
        );
        for import in ["use std::process::*;", "use async_process::Command;"] {
            let src = format!("{import}\nfn f() {{ Command::new(p); }}\n");
            assert_eq!(lines("src/a.rs", &src), [2], "{import}");
        }
        // clap's builder, a comment and a string.
        let clap = "use clap::Command;\nfn f() { Command::new(\"app\"); } // process::Command\nconst S: &str = \"process::Command\";\n";
        assert_eq!(lines("src/cli.rs", clap), [0usize; 0]);
    }

    #[test]
    fn grades() {
        assert_eq!(grade(100), "🦀 CERTIFIED CRAB");
        assert_eq!(grade(10), "☢️ C WITH EXTRA STEPS");
    }
}
