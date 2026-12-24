//! `audit --original <dir>`: does the port carry the code it was meant to replace?

use super::carried::{Port, Skipped, read_text, relative};
use super::pieces::{Index, Match, is_dense, longest_first};
use super::regions::{code_bytes, language};
use crate::lang::is_test_path;
use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// What a piece of text is in the original.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Program text. A port has no use for it unless something runs it.
    Code,
    /// Inside a string or a comment: usage texts, messages, SQL, licences.
    Text,
    /// In a file that is not a program: tables, templates, documentation.
    Data,
}

/// The same text in the port and in the original.
#[derive(Debug, Clone, Serialize)]
pub struct Piece {
    pub kind: Kind,
    /// Where the port has it: `src/main.rs:12`.
    pub port: String,
    /// Where the original has it, with its lines: `legacy/tool.py:1-80`.
    pub original: String,
    /// Length without spaces and braces.
    pub chars: usize,
    /// How it starts.
    pub start: String,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct OriginalReport {
    pub path: String,
    /// Files of the original that were compared.
    pub files: usize,
    /// Of those, the programs long enough to have a piece worth reporting. Without one, no copy
    /// of the code could be found.
    pub programs: usize,
    /// Files and directories that nobody could read.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unreadable: Vec<String>,
    /// Binary and very large files, which were not.
    pub files_left_out: usize,
    /// How many pieces of each kind there are.
    pub code: usize,
    pub text: usize,
    pub data: usize,
    /// The pieces, code first and then the longest first. At most 200: the counts have them all.
    pub pieces: Vec<Piece>,
}

/// Shorter pieces are not reported.
const MIN: usize = 80;
/// Pieces listed. A port that ships the data files of the original shares thousands.
const LISTED: usize = 200;
/// Code that a piece needs to count as such: a usage text may end with the line after it.
const MIN_CODE: usize = 40;

/// The files to compare with: everything under `dir` that is not the port. What can't be listed
/// goes to `unreadable`.
fn files(dir: &Path, port_root: &Path, unreadable: &mut Vec<String>) -> Vec<PathBuf> {
    let port_root = port_root.to_path_buf();
    let port_inside = port_root != dir && port_root.starts_with(dir);
    let port = port_root.clone();
    let mut walk = ignore::WalkBuilder::new(dir);
    // What git ignores counts too: the build output of the original is the original.
    walk.standard_filters(false)
        .hidden(true)
        .filter_entry(move |e| {
            let is_dir = e.file_type().is_some_and(|t| t.is_dir());
            !(is_dir && (e.file_name() == "node_modules" || port_inside && e.path() == port))
        });
    let mut files: Vec<PathBuf> = walk
        .build()
        .filter_map(|e| e.map_err(|e| unreadable.push(e.to_string())).ok())
        .filter(|e| e.file_type().is_some_and(|t| t.is_file()))
        .map(ignore::DirEntry::into_path)
        // The original may live inside the port's directory, but not in Rust.
        .filter(|p| !(p.starts_with(&port_root) && p.extension().is_some_and(|e| e == "rs")))
        .collect();
    files.sort();
    files
}

/// The programs of the original, with the language of each. `dir` may be a single file.
pub(super) fn program_files(dir: &Path, port_root: &Path) -> Vec<(PathBuf, crate::lang::Lang)> {
    files(dir, port_root, &mut Vec::new())
        .into_iter()
        .filter_map(|file| {
            let text = read_text(&file).ok()?;
            let lang = language(&file, &text)?;
            Some((file, lang))
        })
        .collect()
}

pub(super) fn compare(dir: &Path, port_root: &Path, port: &Port) -> Result<OriginalReport> {
    let shown = dir.display().to_string();
    let dir = dir
        .canonicalize()
        .with_context(|| format!("cannot open the original, {shown}"))?;
    if dir == port_root {
        bail!(
            "the original and the port are the same directory: give --original the old program's"
        );
    }
    let index = Index::new(port.texts.iter().map(|t| &t.text), MIN);
    let mut report = OriginalReport {
        path: shown,
        ..OriginalReport::default()
    };
    let mut found: Vec<(Match, Piece)> = Vec::new();
    for file in files(&dir, port_root, &mut report.unreadable) {
        let text = match read_text(&file) {
            Ok(text) => text,
            Err(Skipped::NotText(_)) => {
                report.files_left_out += 1;
                continue;
            }
            Err(Skipped::Unreadable) => {
                report.unreadable.push(relative(&dir, &file));
                continue;
            }
        };
        report.files += 1;
        let dense: Vec<u8> = text.iter().copied().filter(|b| is_dense(*b)).collect();
        if dense.len() >= MIN && language(&file, &text).is_some() {
            report.programs += 1;
        }
        let matches = index.matches(&dense);
        if matches.is_empty() {
            continue;
        }
        let name = if file == dir {
            file.file_name()
                .unwrap_or_default()
                .to_string_lossy()
                .into_owned()
        } else {
            relative(&dir, &file)
        };
        let shared = Shared::new(&file, &text);
        for m in matches {
            let piece = shared.piece(&m, &name, port.texts[m.text].place(m.at));
            found.push((m, piece));
        }
    }
    if report.files == 0 {
        bail!("nothing to compare with under {}", dir.display());
    }
    longest_first(&mut found, |(m, _)| (m.text, m.at, m.end()));
    report.pieces = found.into_iter().map(|(_, piece)| piece).collect();
    // Stable: the longest first within each kind.
    report.pieces.sort_by_key(|p| match p.kind {
        Kind::Code => 0,
        Kind::Data => 1,
        Kind::Text => 2,
    });
    let count = |kind| report.pieces.iter().filter(|p| p.kind == kind).count();
    (report.code, report.text, report.data) =
        (count(Kind::Code), count(Kind::Text), count(Kind::Data));
    report.pieces.truncate(LISTED);
    Ok(report)
}

/// A file that shares something with the port.
pub(super) struct Shared<'a> {
    text: &'a [u8],
    /// Where each dense byte is in the file.
    places: Vec<usize>,
    /// Whether each byte is code; nothing for a file that is not a program.
    code: Option<Vec<bool>>,
}

impl<'a> Shared<'a> {
    pub(super) fn new(path: &Path, text: &'a [u8]) -> Self {
        Shared {
            text,
            places: (0..text.len()).filter(|i| is_dense(text[*i])).collect(),
            code: language(path, text).map(|lang| code_bytes(lang, text)),
        }
    }

    pub(super) fn piece(&self, m: &Match, file: &str, port: String) -> Piece {
        let places = &self.places[m.other_at..m.other_at + m.len];
        let (first, last) = (places[0], places[m.len - 1]);
        let line = |at: usize| 1 + self.text[..at].iter().filter(|b| **b == b'\n').count();
        let kind = match &self.code {
            None => Kind::Data,
            Some(code) if places.iter().filter(|p| code[**p]).count() >= MIN_CODE => Kind::Code,
            Some(_) => Kind::Text,
        };
        let (from, to) = (line(first), line(last));
        Piece {
            kind,
            port,
            original: if from == to {
                format!("{file}:{from}")
            } else {
                format!("{file}:{from}-{to}")
            },
            chars: m.len,
            start: start(&self.text[first..=last]),
        }
    }
}

impl Shared<'_> {
    /// The letters and digits of a match.
    pub(super) fn words(&self, m: &Match) -> String {
        let places = &self.places[m.other_at..m.other_at + m.len];
        words(&self.text[places[0]..=places[m.len - 1]])
    }
}

fn words(text: &[u8]) -> String {
    let kept = text.iter().filter(|b| b.is_ascii_alphanumeric());
    kept.map(|b| char::from(*b)).collect()
}

/// Which of these words, as `Shared::words` gives them, are in the sources of the original. There
/// a message is written with quotes and escapes (`"Usage:\n\"`), so only words are compared. The
/// tests of the original do not count, nor does the corpus itself: they have the answers too.
pub(super) fn said_in(
    dir: &Path,
    port_root: &Path,
    corpus: &[PathBuf],
    wanted: &[&str],
) -> Vec<bool> {
    let mut said = vec![false; wanted.len()];
    if wanted.is_empty() {
        return said;
    }
    let dir = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
    let corpus: HashSet<PathBuf> = corpus
        .iter()
        .filter_map(|c| c.canonicalize().ok())
        .collect();
    // What is missing here only makes an answer unexplained.
    for file in files(&dir, port_root, &mut Vec::new()) {
        if corpus.contains(&file) || is_test_path(&relative(&dir, &file)) {
            continue;
        }
        let Ok(text) = read_text(&file) else { continue };
        if language(&file, &text).is_none() {
            continue;
        }
        let mut plain = Vec::with_capacity(text.len());
        let mut rest = text.iter().copied();
        while let Some(b) = rest.next() {
            if b == b'\\' {
                // Skip the letter of an escape.
                rest.next();
            } else {
                plain.push(b);
            }
        }
        let has = words(&plain);
        for (said, wanted) in said.iter_mut().zip(wanted) {
            *said = *said || has.contains(wanted);
        }
    }
    said
}

/// The first words of a piece, on one line.
fn start(piece: &[u8]) -> String {
    let head = &piece[..piece.len().min(400)];
    let head = String::from_utf8_lossy(head);
    let words = head.split_whitespace().collect::<Vec<_>>().join(" ");
    let clean = words.chars().filter(|c| !c.is_control());
    clean.take(70).collect()
}
