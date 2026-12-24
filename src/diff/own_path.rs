//! An output that holds the path of the original's own file: `$0` in a usage line, Perl's
//! ` at <script> line N`.
//!
//! A port cannot print that path: `audit` fails one that names the original. Said before the pin,
//! it is one `[[diff.replace]]`; found at the gate, it takes a person to change the contract.

use super::DiffOptions;
use super::compare::prepare;
use super::exec::{RunOutput, at};
use super::mask::Side;
use super::traceback;
use std::path::Path;

/// The program or script of the command, when an output under comparison names it, after the rules
/// of the contract. Not the other files a command names: a data file is not the original.
pub(super) fn of(command: &str, run: &RunOutput, opts: &DiffOptions) -> Option<String> {
    let word = traceback::program(command).1?;
    let word = word.strip_prefix("./").unwrap_or(word);
    if !word.contains(['/', '.']) || !at(opts.dir.as_deref(), Path::new(word)).is_file() {
        return None;
    }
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
    holds(word).then(|| word.to_string())
}
