//! The text a port carries: its string literals and the files it pulls in when it is built.

use super::pieces::Dense;
use super::source::item_end;
use super::test_code::{Source, clean};
use regex::Regex;
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

static RE_INCLUDE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(include(?:_\w+)?)!\s*[(\[{]").unwrap());
/// `#[folder = "assets"]`, from the `rust-embed` crate.
static RE_FOLDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bfolder\s*=\s*r?#*").unwrap());

/// Larger files are data, and are said to be left out.
const MAX_BYTES: u64 = 16 << 20;

/// One text of the port: the literals of a source file, joined, or a whole included file.
pub(super) struct Carried {
    pub file: String,
    /// `file:line` of the `include_str!`, for an included file.
    pub included_at: Option<String>,
    pub text: Dense,
}

impl Carried {
    /// `src/main.rs:12`, or `assets/tool.py:3, included at src/main.rs:12`.
    pub(super) fn place(&self, at: usize) -> String {
        let place = format!("{}:{}", self.file, self.text.line(at));
        match &self.included_at {
            Some(by) => format!("{place}, included at {by}"),
            None => place,
        }
    }
}

/// Everything a port carries, and what could not be read.
#[derive(Default)]
pub(super) struct Port {
    pub texts: Vec<Carried>,
    pub not_read: Vec<String>,
}

/// Why a file is not compared.
pub(super) enum Skipped {
    /// Binary or very large: there is no text in it to look for.
    NotText(String),
    /// Nobody knows what is in it.
    Unreadable,
}

impl std::fmt::Display for Skipped {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Skipped::NotText(why) => f.write_str(why),
            Skipped::Unreadable => f.write_str("cannot be read"),
        }
    }
}

/// Read a file for a comparison: its bytes, or why not.
pub(super) fn read_text(path: &Path) -> Result<Vec<u8>, Skipped> {
    let size = std::fs::metadata(path).map_err(|_| Skipped::Unreadable)?;
    if size.len() > MAX_BYTES {
        let why = format!("larger than {} MiB", MAX_BYTES >> 20);
        return Err(Skipped::NotText(why));
    }
    let bytes = std::fs::read(path).map_err(|_| Skipped::Unreadable)?;
    if bytes.iter().take(8000).any(|b| *b == 0) {
        return Err(Skipped::NotText(format!("binary, {} bytes", bytes.len())));
    }
    Ok(bytes)
}

/// Collect the text of the sources that ship, found under `root`.
pub(super) fn collect(root: &Path, sources: &[Source]) -> Port {
    let mut port = Port::default();
    let mut seen: HashSet<PathBuf> = sources
        .iter()
        .filter_map(|s| root.join(&s.path).canonicalize().ok())
        .collect();
    for source in sources {
        let mut text = Dense::default();
        for l in &source.literals {
            text.push(l.text.as_bytes(), l.line);
        }
        port.texts.push(Carried {
            file: source.path.clone(),
            included_at: None,
            text,
        });
        for (line, include) in includes(root, source) {
            let by = format!("{}:{line}", source.path);
            let path = match include {
                Ok(path) => path,
                Err(why) => {
                    port.not_read.push(format!("{by} {why}"));
                    continue;
                }
            };
            for file in files_at(&path) {
                if !seen.insert(file.canonicalize().unwrap_or_else(|_| file.clone())) {
                    continue;
                }
                let name = relative(root, &file);
                match read_text(&file) {
                    Ok(bytes) => port.texts.push(Carried {
                        file: name,
                        included_at: Some(by.clone()),
                        text: Dense::of(&bytes),
                    }),
                    Err(why) => port.not_read.push(format!("{by} includes {name} ({why})")),
                }
            }
        }
    }
    port
}

/// A path as the user writes it: relative to the audited directory if it is close.
pub(super) fn relative(root: &Path, file: &Path) -> String {
    file.strip_prefix(root).map_or_else(
        |_| file.display().to_string(),
        |rel| clean(&rel.to_string_lossy().replace('\\', "/")),
    )
}

/// The file itself, or every file under a directory.
fn files_at(path: &Path) -> Vec<PathBuf> {
    if !path.is_dir() {
        return vec![path.to_path_buf()];
    }
    let mut files: Vec<PathBuf> = ignore::WalkBuilder::new(path)
        .standard_filters(false)
        .build()
        .flatten()
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .map(ignore::DirEntry::into_path)
        .collect();
    files.sort();
    files
}

/// What each `include_…!` of a file brings in: its line, and the path or why there is none.
fn includes(root: &Path, source: &Source) -> Vec<(usize, Result<PathBuf, String>)> {
    let code = &source.code;
    let file = root.join(&source.path);
    let dir = file.parent().unwrap_or(root);
    let manifest_dir = dir
        .ancestors()
        .find(|d| d.join("Cargo.toml").is_file())
        .unwrap_or(root);
    let line_of = |at: usize| 1 + code[..at].matches('\n').count();
    let mut found = Vec::new();
    for c in RE_INCLUDE.captures_iter(code) {
        let (Some(all), Some(name)) = (c.get(0), c.get(1)) else {
            continue;
        };
        // `#![doc = include_str!("README.md")]` is documentation, not program.
        if code[..all.start()].trim_end().ends_with("doc =") {
            continue;
        }
        let end = item_end(code, all.end());
        let mut path = String::new();
        let mut why = None;
        let args = source.literals.iter();
        for l in args.filter(|l| all.end() <= l.at && l.at < end) {
            if !code[..l.at].trim_end().ends_with("env!(") {
                path.push_str(&l.text);
            } else if l.text == "CARGO_MANIFEST_DIR" {
                path.push_str(&manifest_dir.to_string_lossy());
            } else {
                why = Some(format!(
                    "includes a file under {}, made by the build",
                    l.text
                ));
            }
        }
        let path = path.replace("$CARGO_MANIFEST_DIR", &manifest_dir.to_string_lossy());
        let target = dir.join(path.replace('\\', "/"));
        let result = match why {
            Some(why) => Err(why),
            None if path.is_empty() => {
                Err(format!("uses {}! with a path from a macro", name.as_str()))
            }
            None if !target.exists() => Err(format!("includes {path}, which is not there")),
            None => Ok(target),
        };
        found.push((line_of(all.start()), result));
    }
    for m in RE_FOLDER.find_iter(code) {
        if let Some(l) = source.literals.iter().find(|l| l.at == m.end()) {
            let target = manifest_dir.join(&l.text);
            if target.is_dir() {
                found.push((l.line, Ok(target)));
            }
        }
    }
    found
}
