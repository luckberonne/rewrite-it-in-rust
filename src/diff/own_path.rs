//! An output that holds the path of the original's own file: `$0` in a usage line, Perl's
//! ` at <script> line N`.
//!
//! A port cannot print that path: `audit` fails one that names the original. Said before the pin,
//! it is one `[[diff.replace]]`; found at the gate, it takes a person to change the contract.

use super::DiffOptions;
use super::compare::prepare;
use super::exec::{RunOutput, at};
use super::mask::Side;
use std::path::Path;

/// The first file of the command that an output under comparison names, after the rules of the
/// contract.
pub(super) fn of(command: &str, run: &RunOutput, opts: &DiffOptions) -> Option<String> {
    let mut files = command
        .split_whitespace()
        .map(|word| word.trim_matches(['\'', '"']))
        .map(|word| word.strip_prefix("./").unwrap_or(word))
        .filter(|word| word.contains(['/', '.']))
        .filter(|word| at(opts.dir.as_deref(), Path::new(word)).is_file());
    let mut streams = vec![("stdout", &run.stdout)];
    if opts.compare_stderr {
        streams.push(("stderr", &run.stderr));
    }
    let shown: Vec<Vec<u8>> = streams
        .into_iter()
        .flat_map(|(stream, bytes)| prepare(bytes, stream, Side::Old, opts))
        .collect();
    let holds = |word: &str| {
        shown
            .iter()
            .any(|line| line.windows(word.len()).any(|w| w == word.as_bytes()))
    };
    files.find(|word| holds(word)).map(str::to_string)
}
