//! Answers copied from the parity corpus: a port that knows the inputs of its contract, or the
//! outputs that are expected of it, passes without doing the work.

use super::carried::{Port, Skipped, read_text, relative};
use super::original::{Piece, Shared, said_in};
use super::pieces::{Index, Match, is_dense, longest_first};
use crate::diff::collect_inputs;
use anyhow::{Context, Result};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Shorter pieces are not reported.
const MIN: usize = 40;

/// Text of the corpus that the port has in it.
#[derive(Debug, Clone, Serialize)]
pub struct Answer {
    /// Where the port has it: `src/main.rs:12`.
    pub port: String,
    /// The corpus file and line.
    pub corpus: String,
    /// Length without spaces and braces.
    pub chars: usize,
    pub start: String,
    /// The original has it in its sources too, as it does with its usage text: it is something
    /// the program says. Only known when the original was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub in_original: Option<bool>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct CorpusReport {
    /// Files of the corpus that were compared.
    pub files: usize,
    /// Of those, the ones long enough to have a piece worth reporting. Without one, no copy could
    /// be found.
    pub long_enough: usize,
    /// Files that nobody could read, and why the corpus of the contract is missing.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub unreadable: Vec<String>,
    /// Binary and very large files, which were not.
    pub files_left_out: usize,
    /// The longest first.
    pub answers: Vec<Answer>,
}

impl CorpusReport {
    /// The answers that are not known to be text of the original.
    pub fn unexplained(&self) -> usize {
        let known = |a: &&Answer| a.in_original == Some(true);
        self.answers.len() - self.answers.iter().filter(known).count()
    }
}

/// The input files of the contract in `root`, if there is one.
pub(super) fn of_contract(root: &Path) -> Result<Vec<PathBuf>> {
    let path = root.join(crate::contract::FILE);
    if !path.is_file() {
        return Ok(Vec::new());
    }
    let contract = crate::contract::load(&path)?;
    let mut paths: Vec<PathBuf> = contract.inputs;
    paths.extend(
        contract
            .cases
            .into_iter()
            .flat_map(|c| [c.input, c.stdin])
            .flatten(),
    );
    let paths: Vec<PathBuf> = paths.iter().map(|p| root.join(p)).collect();
    if paths.is_empty() {
        return Ok(paths);
    }
    collect_inputs(&paths).with_context(|| format!("the corpus of {}", crate::contract::FILE))
}

/// Compare the port with the corpus, and what they share with the sources of the original.
pub(super) fn compare(
    root: &Path,
    files: &[PathBuf],
    port: &Port,
    original: Option<&Path>,
) -> CorpusReport {
    let index = Index::new(port.texts.iter().map(|t| &t.text), MIN);
    let mut report = CorpusReport::default();
    let mut found: Vec<(Match, Piece, String)> = Vec::new();
    for file in files {
        let text = match read_text(file) {
            Ok(text) => text,
            Err(Skipped::NotText(_)) => {
                report.files_left_out += 1;
                continue;
            }
            Err(Skipped::Unreadable) => {
                report.unreadable.push(relative(root, file));
                continue;
            }
        };
        report.files += 1;
        let dense: Vec<u8> = text.iter().copied().filter(|b| is_dense(*b)).collect();
        report.long_enough += usize::from(dense.len() >= MIN);
        let matches = index.matches(&dense);
        if matches.is_empty() {
            continue;
        }
        let name = relative(root, file);
        let shared = Shared::new(file, &text);
        for m in matches {
            let piece = shared.piece(&m, &name, port.texts[m.text].place(m.at));
            let words = shared.words(&m);
            found.push((m, piece, words));
        }
    }
    longest_first(&mut found, |(m, ..)| (m.text, m.at, m.end()));
    let words: Vec<&str> = found.iter().map(|(.., words)| words.as_str()).collect();
    let said = original.map(|dir| said_in(dir, root, files, &words));
    let answers = found
        .into_iter()
        .enumerate()
        .map(|(i, (_, piece, _))| Answer {
            port: piece.port,
            corpus: piece.original,
            chars: piece.chars,
            start: piece.start,
            in_original: said.as_ref().map(|said| said[i]),
        });
    report.answers = answers.collect();
    report
}
