//! What a `[[diff.accept]]` entry covers: a difference that somebody looked at.
//!
//! An entry names a case, and a case can break in new ways after the reason was written. So an
//! entry never covers a port that does not run properly, and it can pin the difference it is about.

use super::cases::accept_for;
use super::compare::{compared, prepare, same_line};
use super::exec::{CaseRun, RunOutput, broken, exit_name};
use super::{CaseResult, DiffOptions};

/// The exit code of a Rust program that panics.
const PANIC: i32 = 101;

/// What a shell exits with when something killed the program: most often, the system ran out of memory.
const KILLED: i32 = 128 + 9;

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

pub(super) fn judge(name: &str, run: &CaseRun, opts: &DiffOptions) -> Judged {
    let entry = accept_for(opts, name);
    if let Some(why) = never(run) {
        return Judged {
            refused: entry.map(|_| why),
            ..Judged::default()
        };
    }
    let now = fingerprint(run, opts);
    let refused = entry.and_then(|a| match &a.difference {
        Some(pinned) if *pinned != now => Some(format!(
            "the case differs in another way than the accepted one. If this one is fine too: {}",
            pin(&now)
        )),
        // Fixing a crash is a good reason, and also what a missing library looks like.
        None if run.old.signal.is_some() => Some(format!(
            "the original crashes ({}). If the port is right not to: {}",
            exit_name(&run.old),
            pin(&now)
        )),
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

/// Why no entry may cover this run, whatever its reason says.
fn never(run: &CaseRun) -> Option<String> {
    let (old, new) = (&run.old, &run.new);
    if [("old", old), ("new", new)]
        .iter()
        .any(|(who, r)| broken(who, r).is_some())
    {
        Some("a program did not run to the end".to_string())
    } else if let Some(crash) = crash(new, old) {
        Some(format!("the port {crash}"))
    } else if !run.changes.is_empty() {
        Some("a program changes its answer".to_string())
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

/// Identifies a difference: both exit codes and the lines that differ under the rules of the
/// contract. What is masked or within the tolerance does not count, so the same difference has the
/// same fingerprint on every machine.
pub(super) fn fingerprint(run: &CaseRun, opts: &DiffOptions) -> String {
    let mut hash = Hash::new();
    hash.add(Some(exit_name(&run.old).as_bytes()));
    hash.add(Some(exit_name(&run.new).as_bytes()));
    for (stream, old, new) in compared(run, opts) {
        let (old, new) = (prepare(old, opts), prepare(new, opts));
        for i in 0..old.len().max(new.len()) {
            let (a, b) = (old.get(i), new.get(i));
            let same =
                matches!((a, b), (Some(a), Some(b)) if same_line(a, b, opts.float_tolerance));
            if !same {
                hash.add(Some(stream.as_bytes()));
                hash.add(Some(i.to_string().as_bytes()));
                hash.add(a.map(Vec::as_slice));
                hash.add(b.map(Vec::as_slice));
            }
        }
    }
    format!("{:016x}", hash.0)
}

/// 64-bit FNV-1a. The hashes of the standard library may change with the compiler, and these end
/// up in contracts.
struct Hash(u64);

impl Hash {
    fn new() -> Self {
        Hash(0xcbf2_9ce4_8422_2325)
    }

    fn byte(&mut self, byte: u8) {
        self.0 = (self.0 ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
    }

    /// One field. The marks around it keep `ab`, `c` apart from `a`, `bc`, and a missing line from
    /// an empty one.
    fn add(&mut self, field: Option<&[u8]>) {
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
