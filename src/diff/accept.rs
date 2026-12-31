//! What a `[[diff.accept]]` entry covers: a difference that somebody looked at.
//!
//! An entry names a case, and a case can break in new ways after the reason was written. So an
//! entry never covers a port that does not run properly, and it can pin the difference it is about.

use super::cases::accept_for;
use super::compare::{compared, counted, prepare, same_line};
use super::compare_as::{self, file_output};
use super::exec::{CaseRun, RunOutput, broken, exit_name};
use super::mask::Side;
use super::steps::{StepExit, step_exits};
use super::tree::{Entry, Kind, show_path};
use super::written::{FileProblem, Written};
use super::{CaseResult, DiffOptions};
use std::fs::File;
use std::io::{BufReader, Write};

/// The exit code of a Rust program that panics.
pub(super) const PANIC: i32 = 101;

/// What a shell exits with when something killed the program: most often, the system ran out of memory.
pub(super) const KILLED: i32 = 128 + 9;

/// What the contract says about a case that differs.
#[derive(Default)]
pub(super) struct Judged {
    /// The reason of the entry that covers it.
    pub(super) accepted: Option<String>,
    pub(super) pinned: bool,
    /// Identifies the difference. `None` when no entry could cover it.
    pub(super) difference: Option<String>,
    /// Why the entry of this case does not cover it.
    pub(super) refused: Option<String>,
}

pub(super) fn judge(name: &str, run: &CaseRun, files: &Written<'_>, opts: &DiffOptions) -> Judged {
    let entry = accept_for(opts, name);
    if let Some(why) = never(run, files) {
        return Judged {
            refused: entry.map(|_| why),
            ..Judged::default()
        };
    }
    let now = fingerprint(run, files, opts);
    let refused = entry.and_then(|a| match &a.difference {
        Some(pinned) if *pinned != now => Some(format!(
            "the case differs in another way than the accepted one. If this one is fine too: {}",
            pin(&now)
        )),
        // Fixing a crash is a good reason, and also what a missing library looks like.
        None => original_crashes(run).map(|how| {
            format!(
                "the original crashes ({how}). If the port is right not to: {}",
                pin(&now)
            )
        }),
        _ => None,
    });
    let covering = entry.filter(|_| refused.is_none());
    Judged {
        accepted: covering.map(|a| a.reason.clone()),
        pinned: covering.is_some_and(|a| a.difference.is_some()),
        difference: Some(now),
        refused,
    }
}

fn original_crashes(run: &CaseRun) -> Option<String> {
    let earlier = || {
        let step = step_exits(run).into_iter().find(StepExit::old_crashes)?;
        Some(format!("{} in {}", step.old, step.label()))
    };
    match run.old.signal {
        Some(_) => Some(exit_name(&run.old)),
        None => earlier(),
    }
}

/// Why no entry may cover this run, whatever its reason says.
fn never(run: &CaseRun, files: &Written<'_>) -> Option<String> {
    let (old, new) = (&run.old, &run.new);
    if [("old", old), ("new", new)]
        .iter()
        .any(|(who, r)| broken(who, r).is_some())
    {
        Some("a program did not run to the end".to_string())
    } else if let Some(crash) =
        crash(new, old).or_else(|| step_exits(run).iter().find_map(StepExit::crash))
    {
        Some(format!("the port {crash}"))
    } else if !run.changes.is_empty() {
        Some("a program changes its answer".to_string())
    } else if files.unreadable() {
        Some("a file could not be read".to_string())
    } else {
        None
    }
}

/// How `r` died, if it did. A panic is an exit code like any other when both programs end with it.
fn crash(r: &RunOutput, other: &RunOutput) -> Option<String> {
    if r.signal.is_some() {
        Some(format!("crashes ({})", exit_name(r)))
    } else if r.code == Some(PANIC) && other.code != Some(PANIC) {
        Some(format!("panics (exit {PANIC})"))
    } else if r.code == Some(KILLED) && other.code != Some(KILLED) {
        Some(format!("was killed (exit {KILLED})"))
    } else {
        None
    }
}

/// The line of `riir.toml` that limits an entry to one difference.
pub(super) fn pin(difference: &str) -> String {
    format!("difference = \"{difference}\"")
}

/// Something `fingerprint` could have returned.
pub(crate) fn is_fingerprint(text: &str) -> bool {
    text.len() == 16
        && text
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// Identifies a difference: both exit codes, and the lines and files that differ under the rules of
/// the contract. What is masked or within the tolerance does not count, so the same difference has the
/// same fingerprint on every machine.
fn fingerprint(run: &CaseRun, files: &Written<'_>, opts: &DiffOptions) -> String {
    let opts = &*counted(run, opts);
    let mut hash = Hash::new();
    hash.add(Some(exit_name(&run.old).as_bytes()));
    hash.add(Some(exit_name(&run.new).as_bytes()));
    // Only what the lines below do not hold: these hashes are in people's contracts.
    for step in step_exits(run).iter().filter(|s| s.hidden(opts)) {
        hash.add(Some(step.label().as_bytes()));
        hash.add(Some(step.old.as_bytes()));
        hash.add(Some(step.new.as_bytes()));
    }
    for (stream, old, new) in compared(run, opts) {
        hash.add_output(stream, stream, old, new, opts);
    }
    if !files.diffs.is_empty() {
        add_files(&mut hash, files, opts);
    }
    hash.text()
}

fn add_files(hash: &mut Hash, files: &Written<'_>, opts: &DiffOptions) {
    let names = files.names();
    for d in &files.diffs {
        hash.add(Some(d.path.as_bytes()));
        let Some(name) = names.get(&d.path) else {
            continue;
        };
        let sides = files.sides(name);
        if d.problem != FileProblem::Content {
            hash.add(Some(format!("{:?}", d.problem).as_bytes()));
            for side in sides {
                hash.add(
                    side.map(|e| mark(e, d.problem))
                        .as_deref()
                        .map(str::as_bytes),
                );
            }
        } else if let Some((path, old, new)) = files.texts(name) {
            hash.add_output(&path, &file_output(&path), &old, &new, opts);
        } else {
            for side in sides {
                hash.add_file(side);
            }
        }
    }
}

/// What one side of a difference is, when it is not about the contents.
fn mark(entry: &Entry, problem: FileProblem) -> String {
    match (problem, &entry.kind) {
        (FileProblem::Permissions, _) => format!("{:o}", entry.mode),
        (FileProblem::Target, Kind::Link(to)) => show_path(to),
        (_, kind) => kind.name().to_string(),
    }
}

/// 64-bit FNV-1a. The hashes of the standard library may change with the compiler, and these end
/// up in contracts.
pub(super) struct Hash(u64);

impl Hash {
    /// 16 characters for one text.
    pub(super) fn of(text: &str) -> String {
        let mut hash = Hash::new();
        hash.add(Some(text.as_bytes()));
        hash.text()
    }

    pub(super) fn text(&self) -> String {
        format!("{:016x}", self.0)
    }

    pub(super) fn new() -> Self {
        Hash(0xcbf2_9ce4_8422_2325)
    }

    pub(super) fn value(&self) -> u64 {
        self.0
    }

    fn byte(&mut self, byte: u8) {
        self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }

    /// How two outputs differ. The contract knows them as `output`.
    fn add_output(&mut self, name: &str, output: &str, old: &[u8], new: &[u8], opts: &DiffOptions) {
        let Some(entry) = opts.compare_as(output) else {
            let (old, new) = (
                prepare(old, output, Side::Old, opts),
                prepare(new, output, Side::New, opts),
            );
            return self.add_lines(name, &old, &new, opts.float_tolerance);
        };
        if let Some(difference) = compare_as::fingerprint(entry, output, old, new, opts) {
            self.add(Some(name.as_bytes()));
            self.add(Some(&difference.to_be_bytes()));
        }
    }

    /// The lines that differ between two outputs.
    pub(super) fn add_lines(
        &mut self,
        stream: &str,
        old: &[Vec<u8>],
        new: &[Vec<u8>],
        tolerance: Option<f64>,
    ) {
        for i in 0..old.len().max(new.len()) {
            let (a, b) = (old.get(i), new.get(i));
            let same = matches!((a, b), (Some(a), Some(b)) if same_line(a, b, tolerance));
            if !same {
                self.add(Some(stream.as_bytes()));
                self.add(Some(i.to_string().as_bytes()));
                self.add(a.map(Vec::as_slice));
                self.add(b.map(Vec::as_slice));
            }
        }
    }

    /// All of a file that is not text, or is too large to look at its lines.
    fn add_file(&mut self, entry: Option<&Entry>) {
        let mut own = Hash::new();
        let read = entry.is_some_and(|e| {
            File::open(&e.at)
                .and_then(|f| std::io::copy(&mut BufReader::new(f), &mut own))
                .is_ok()
        });
        self.add(read.then(|| own.0.to_be_bytes()).as_ref().map(|b| &b[..]));
    }

    /// One field. The marks around it keep `ab`, `c` apart from `a`, `bc`, and a missing line from
    /// an empty one.
    pub(super) fn add(&mut self, field: Option<&[u8]>) {
        match field {
            None => self.byte(0),
            Some(bytes) => {
                self.byte(1);
                for b in bytes.len().to_string().bytes().chain(*b":") {
                    self.byte(b);
                }
                for b in bytes {
                    self.byte(*b);
                }
            }
        }
    }
}

impl Write for Hash {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        for b in bytes {
            self.byte(*b);
        }
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// What an accepted case does today, for the reports: ``now: exit status differs: old 0, new 1;
/// stdout differs at line 1 (`3` → `2`)``.
pub fn current_difference(c: &CaseResult) -> String {
    let problems: Vec<String> = c
        .problems
        .iter()
        .map(|p| match &c.first_diff {
            Some(d) if p.starts_with(&format!("{} differs at", d.stream)) => {
                format!("{p} (`{}` → `{}`)", d.old, d.new)
            }
            _ => p.clone(),
        })
        .collect();
    format!("now: {}", problems.join("; "))
}

/// How to limit the entry of an accepted case, when nothing does yet.
pub fn pin_hint(c: &CaseResult) -> Option<String> {
    c.difference
        .as_ref()
        .filter(|_| c.accepted.is_some() && !c.pinned)
        .map(|d| pin(d))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hash(fields: &[Option<&str>]) -> u64 {
        let mut hash = Hash::new();
        for f in fields {
            hash.add(f.map(str::as_bytes));
        }
        hash.0
    }

    /// These values are in people's contracts.
    #[test]
    fn fingerprints_do_not_change_with_the_version() {
        assert_eq!(hash(&[]), 0xcbf2_9ce4_8422_2325);
        assert_eq!(hash(&[Some("0"), Some("0"), None]), 0xaa21_48a1_69ba_345f);
    }

    #[test]
    fn fields_do_not_run_together() {
        assert_ne!(
            hash(&[Some("ab"), Some("c")]),
            hash(&[Some("a"), Some("bc")])
        );
        assert_ne!(hash(&[Some("")]), hash(&[None]));
        assert!(is_fingerprint("0123456789abcdef"));
        for no in ["", "0123", "0123456789ABCDEF", "0123456789abcdeg"] {
            assert!(!is_fingerprint(no), "{no}");
        }
    }
}
