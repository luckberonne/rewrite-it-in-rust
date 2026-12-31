//! Whether two outputs are the same, under the rules of the contract.

use super::compare_as;
use super::exec::{CaseRun, RunOutput, broken, exit_name};
use super::mask::{Side, apply_all};
use super::quiet::last_error;
use super::show::{clip, describe, visible};
use super::steps::step_exits;
use super::written::{self, FileProblem, Written, is_blank};
use super::{DiffOptions, FirstDiff};
use regex::bytes::{Match, Regex};
use serde::Serialize;
use std::borrow::Cow;
use std::sync::LazyLock;

/// Lines as raw bytes: lossy UTF-8 decoding would make different invalid bytes look equal.
pub(super) fn normalize(bytes: &[u8], trim: bool) -> Vec<Vec<u8>> {
    let mut lines: Vec<Vec<u8>> = bytes
        .split(|b| *b == b'\n')
        .map(|l| {
            if trim {
                l.trim_ascii_end().to_vec()
            } else {
                l.to_vec()
            }
        })
        .collect();
    if trim {
        while lines.last().is_some_and(Vec::is_empty) {
            lines.pop();
        }
    }
    lines
}

pub(super) fn show_line(line: Option<&Vec<u8>>) -> String {
    match line {
        None => "<end of output>".to_string(),
        Some(l) => clip(&visible(l)),
    }
}

/// Nothing in the streams and files that get compared.
pub(super) fn leaves_nothing(r: &RunOutput, opts: &DiffOptions) -> bool {
    r.printed().trim_ascii().is_empty()
        && !(opts.compare_stderr && !r.printed_err().trim_ascii().is_empty())
        && is_blank(&r.files, &opts.files)
}

/// Both programs failed and left nothing to compare. Returns what to report if no other case
/// has any evidence: one case like this is a case (a missing file), a whole run of them is not.
pub(super) fn silent_failure(
    old: &RunOutput,
    new: &RunOutput,
    opts: &DiffOptions,
) -> Option<Vec<String>> {
    let quiet = |r: &RunOutput| r.code.is_some_and(|c| c != 0) && leaves_nothing(r, opts);
    if !quiet(old) || !quiet(new) {
        return None;
    }
    let mut problems = vec![format!(
        "nothing compared: both exit {} and print nothing to stdout",
        exit_name(old)
    )];
    for (who, r) in [("old", old), ("new", new)] {
        if let Some(line) = last_error(r) {
            problems.push(format!("{who} stderr: {line}"));
        }
    }
    Some(problems)
}

/// How run number `run` of a program differs from its first one on the same case.
pub(super) fn changed_between_runs(
    who: &str,
    first: &RunOutput,
    again: &RunOutput,
    run: usize,
    opts: &DiffOptions,
) -> Option<String> {
    // The first run was fine, so whatever is broken now is news.
    if let Some(problem) = broken(who, again) {
        return Some(format!("{problem} on run {run}, but not on run 1"));
    }
    if (first.code, first.signal) != (again.code, again.signal) {
        return Some(format!(
            "{who} changes between runs: exit {} on run 1, {} on run {run}",
            exit_name(first),
            exit_name(again)
        ));
    }
    let mut streams = vec![("stdout", &first.stdout, &again.stdout)];
    if opts.compare_stderr {
        streams.push(("stderr", &first.stderr, &again.stderr));
    }
    let seen: Vec<(&[u8], &[u8])> = streams.iter().map(|(_, a, b)| (&a[..], &b[..])).collect();
    let numbered = opts.numbered(&seen);
    let opts = &*numbered;
    let on_streams = streams.into_iter().find_map(|(stream, a, b)| {
        if a == b {
            return None;
        }
        let d = difference(stream, a, b, opts)?;
        Some(format!(
            "{who} changes between runs: {stream} {} is `{}` on run 1, `{}` on run {run}",
            d.at(),
            d.old,
            d.new
        ))
    });
    on_streams.or_else(|| {
        let now = format!("run {run}");
        let files = written::compare(&first.files, &again.files, ["run 1", &now], opts);
        // A file that neither run could be read from did not change: the tool could not read it,
        // and the comparison of the two programs says so.
        let d = files.diffs.iter().find(|d| {
            d.problem != FileProblem::Unreadable
                || !(first.files.unreadable(&d.path) && again.files.unreadable(&d.path))
        })?;
        Some(match &d.first_diff {
            Some(line) => format!(
                "{who} changes between runs: `{}` {} is `{}` on run 1, `{}` on run {run}",
                d.path,
                line.at(),
                line.old,
                line.new
            ),
            None => format!("{who} changes between runs: `{}` {}", d.path, d.text),
        })
    })
}

/// CRLF as LF, when the contract says that line endings may differ.
pub(super) fn line_endings(bytes: &[u8], opts: &DiffOptions) -> Vec<u8> {
    if !opts.ignore_crlf {
        return bytes.to_vec();
    }
    let mut out = Vec::with_capacity(bytes.len());
    for (i, b) in bytes.iter().enumerate() {
        if *b != b'\r' || bytes.get(i + 1) != Some(&b'\n') {
            out.push(*b);
        }
    }
    out
}

/// An output after the contract's replacements. `stream` is what the reports call it, and decides
/// which replacements apply.
pub(super) fn masked(bytes: &[u8], stream: &str, side: Side, opts: &DiffOptions) -> Vec<u8> {
    apply_all(line_endings(bytes, opts), stream, side, opts)
}

/// Output lines after the contract's replacements and whitespace rules.
pub(crate) fn prepare(bytes: &[u8], stream: &str, side: Side, opts: &DiffOptions) -> Vec<Vec<u8>> {
    normalize(
        &masked(bytes, stream, side, opts),
        opts.ignore_trailing_whitespace,
    )
}

/// Where two outputs differ first, under the rules of the contract for `stream`.
pub(crate) fn difference(
    stream: &str,
    old: &[u8],
    new: &[u8],
    opts: &DiffOptions,
) -> Option<FirstDiff> {
    match opts.compare_as(stream) {
        Some(entry) => compare_as::difference(entry, stream, old, new, opts),
        None => first_diff(
            stream,
            &prepare(old, stream, Side::Old, opts),
            &prepare(new, stream, Side::New, opts),
            opts.float_tolerance,
        ),
    }
}

pub(super) static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?").unwrap());

/// The text around the numbers of a line, and the numbers.
pub(super) fn split_numbers(line: &[u8]) -> (Vec<&[u8]>, Vec<Match<'_>>) {
    let mut gaps = Vec::new();
    let mut numbers = Vec::new();
    let mut last = 0;
    for m in NUMBER.find_iter(line) {
        gaps.push(&line[last..m.start()]);
        last = m.end();
        numbers.push(m);
    }
    gaps.push(&line[last..]);
    (gaps, numbers)
}

/// The text around the numbers matches. Whitespace counts, with one exception: in a fixed-width
/// column (every number keeps its first or its last position), the padding next to a number that
/// changed may absorb the change (`  0.1` and `0.101`).
pub(super) fn same_text(a: (&[&[u8]], &[Match<'_>]), b: (&[&[u8]], &[Match<'_>])) -> bool {
    let ((gaps_a, nums_a), (gaps_b, nums_b)) = (a, b);
    if gaps_a == gaps_b {
        return true;
    }
    let in_columns = nums_a
        .iter()
        .zip(nums_b)
        .all(|(x, y)| x.start() == y.start() || x.end() == y.end());
    let changed = |i: usize| nums_a[i].as_bytes() != nums_b[i].as_bytes();
    let blank = |b: &u8| matches!(b, b' ' | b'\t');
    let trim = |gap: &[u8], left: bool, right: bool| -> Vec<u8> {
        let from = if left {
            gap.iter().take_while(|b| blank(b)).count()
        } else {
            0
        };
        let rest = &gap[from..];
        let cut = if right {
            rest.iter().rev().take_while(|b| blank(b)).count()
        } else {
            0
        };
        rest[..rest.len() - cut].to_vec()
    };
    in_columns
        && gaps_a.iter().zip(gaps_b).enumerate().all(|(i, (x, y))| {
            let left = i > 0 && changed(i - 1);
            let right = i < nums_a.len() && changed(i);
            trim(x, left, right) == trim(y, left, right)
        })
}

/// Digits and a sign: a count, an id, a year. Rounding never explains a difference between two.
pub(super) fn is_integer(number: &[u8]) -> bool {
    number
        .iter()
        .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-'))
}

/// Equal lines, or lines whose numbers are within the tolerance and whose text matches. Integers
/// must be equal; an integer against a decimal (`3` and `3.0`) is a comparison of decimals.
pub(super) fn same_line(a: &[u8], b: &[u8], tolerance: Option<f64>) -> bool {
    if a == b {
        return true;
    }
    let Some(tolerance) = tolerance else {
        return false;
    };
    let ((gaps_a, nums_a), (gaps_b, nums_b)) = (split_numbers(a), split_numbers(b));
    nums_a.len() == nums_b.len()
        && same_text((&gaps_a, &nums_a), (&gaps_b, &nums_b))
        && nums_a.iter().zip(&nums_b).all(|(x, y)| {
            let named = in_a_name(a, x) || in_a_name(b, y);
            x.as_bytes() == y.as_bytes()
                || !named && same_number(x.as_bytes(), y.as_bytes(), tolerance)
        })
}

/// Part of a version, an address or a file name, and no quantity: `1.2.3`, `10.0.0.1`,
/// `dump.20261231`, `libz.so.1.10`. A range (`0.5..0.7`, `0.5-0.7`) has two quantities, and the dot
/// of `approx.0.5` ends a word.
fn in_a_name(line: &[u8], m: &Match<'_>) -> bool {
    let of_number = |b: u8| b.is_ascii_digit() || b == b'.';
    let two_dots = |at: usize| line[at..].starts_with(b"..");
    // A sign is not part of the number before it.
    let mut from = m.start() + usize::from(matches!(line[m.start()], b'+' | b'-'));
    while from > 0 && of_number(line[from - 1]) && !two_dots(from - 1) {
        from -= 1;
    }
    let mut to = m.end();
    while to < line.len() && of_number(line[to]) && !two_dots(to) && !two_dots(to - 1) {
        to += 1;
    }
    let mut run = &line[from..to];
    while let [rest @ .., b'.'] = run {
        run = rest;
    }
    let word = |b: &&u8| b.is_ascii_alphanumeric() || matches!(**b, b'.' | b'_' | b'-');
    let before = &line[..from];
    // `1.2.3-1.10`: what follows a version is part of it.
    if let [earlier @ .., b'-' | b'+'] = before
        && let from = earlier.len() - earlier.iter().rev().take_while(|b| of_number(**b)).count()
        && dots(&earlier[from..]) > 1
        && !earlier[from..].windows(2).any(|w| w == b"..")
    {
        return true;
    }
    let after_word = before.last().is_some_and(u8::is_ascii_alphabetic);
    let Some(rest) = run.strip_prefix(b".") else {
        return dots(run) > 1;
    };
    if !after_word {
        return dots(rest) > 1;
    }
    // `libfoo.1.10.dylib`: the name goes on.
    let goes_on = matches!(&line[from + run.len()..], [b'.', c, ..] if c.is_ascii_alphabetic());
    // `dump.20261231` and `lib.so.1.10`, but not `Rs.1.50`.
    goes_on || dots(rest) != 1 || before.iter().rev().take_while(word).any(|b| *b == b'.')
}

fn dots(run: &[u8]) -> usize {
    run.iter().filter(|b| **b == b'.').count()
}

/// Two integers match only as text. So do numbers too large for an `f64` (`1e309`): they would all
/// become infinity, which is within any tolerance of everything.
pub(super) fn same_number(x: &[u8], y: &[u8], tolerance: f64) -> bool {
    if x == y {
        return true;
    }
    if is_integer(x) && is_integer(y) {
        return false;
    }
    let (Some(x), Some(y)) = (value(x), value(y)) else {
        return false;
    };
    (x - y).abs() <= tolerance * scale(x, y)
}

/// `None` for a number too large for an `f64`.
fn value(number: &[u8]) -> Option<f64> {
    let number: f64 = std::str::from_utf8(number).ok()?.parse().ok()?;
    number.is_finite().then_some(number)
}

/// What a tolerance is relative to: the larger number, or 1 below it.
fn scale(x: f64, y: f64) -> f64 {
    x.abs().max(y.abs()).max(1.0)
}

/// The two numbers that differ the most between outputs that match under a tolerance.
#[derive(Debug, Clone, Serialize)]
pub struct Deviation {
    pub case: String,
    pub stream: String,
    pub line: usize,
    /// In an output read as JSON, how to get to the number.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    pub old: String,
    pub new: String,
    /// Relative to the larger number, absolute below 1: what `float_tolerance` is compared with.
    pub deviation: f64,
}

impl Deviation {
    /// Look at the numbers of pairs of texts. Each comes with its line, from 0.
    pub(super) fn largest<'t>(
        case: &str,
        stream: &str,
        pairs: impl Iterator<Item = (usize, &'t [u8], &'t [u8])>,
    ) -> Option<Deviation> {
        let mut largest: Option<Deviation> = None;
        for (i, a, b) in pairs.filter(|(_, a, b)| a != b) {
            for (x, y) in NUMBER.find_iter(a).zip(NUMBER.find_iter(b)) {
                let (Some(p), Some(q)) = (value(x.as_bytes()), value(y.as_bytes())) else {
                    continue;
                };
                let found = (p - q).abs() / scale(p, q);
                if found > largest.as_ref().map_or(0.0, |l| l.deviation) {
                    largest = Some(Deviation {
                        case: case.to_string(),
                        stream: stream.to_string(),
                        line: i + 1,
                        path: None,
                        old: show_line(Some(&x.as_bytes().to_vec())),
                        new: show_line(Some(&y.as_bytes().to_vec())),
                        deviation: found,
                    });
                }
            }
        }
        largest
    }
}

/// The largest deviation between two outputs that match.
pub(crate) fn largest_deviation(
    case: &str,
    stream: &str,
    old: &[u8],
    new: &[u8],
    opts: &DiffOptions,
) -> Option<Deviation> {
    if let Some(entry) = opts.compare_as(stream) {
        return compare_as::deviation(entry, case, stream, old, new, opts);
    }
    opts.float_tolerance?;
    line_deviation(
        case,
        stream,
        &prepare(old, stream, Side::Old, opts),
        &prepare(new, stream, Side::New, opts),
    )
}

pub(super) fn line_deviation(
    case: &str,
    stream: &str,
    old: &[Vec<u8>],
    new: &[Vec<u8>],
) -> Option<Deviation> {
    let lines = old.iter().zip(new).enumerate();
    Deviation::largest(case, stream, lines.map(|(i, (a, b))| (i, &a[..], &b[..])))
}

/// The first line where two outputs differ, from 0.
pub(super) fn first_difference(
    old: &[Vec<u8>],
    new: &[Vec<u8>],
    tolerance: Option<f64>,
) -> Option<usize> {
    let n = old.len().max(new.len());
    (0..n).find(|i| match (old.get(*i), new.get(*i)) {
        (Some(a), Some(b)) => !same_line(a, b, tolerance),
        _ => true,
    })
}

pub(crate) fn first_diff(
    stream: &str,
    old: &[Vec<u8>],
    new: &[Vec<u8>],
    tolerance: Option<f64>,
) -> Option<FirstDiff> {
    first_difference(old, new, tolerance).map(|i| describe(stream, i, old, new))
}

/// Files named in the problems of a case: a wrong path makes them all differ.
const FILES_SHOWN: usize = 10;

pub(super) const BOTH_CRASHED: &str = "both programs crashed";

/// The options for a case that ran: its numbered masks start from what both programs printed.
pub(super) fn counted<'a>(run: &CaseRun, opts: &'a DiffOptions) -> Cow<'a, DiffOptions> {
    let streams: Vec<_> = compared(run, opts)
        .into_iter()
        .map(|(_, old, new)| (old, new))
        .collect();
    opts.numbered(&streams)
}

/// Why a case fails, and the first line that differs. No problems: the case matches.
pub(super) fn problems(
    run: &CaseRun,
    files: &Written<'_>,
    opts: &DiffOptions,
) -> (Vec<String>, Option<FirstDiff>) {
    let opts = &*counted(run, opts);
    let (old, new) = (&run.old, &run.new);
    let mut problems = Vec::new();
    let mut diff = None;
    for (who, r) in [("old", old), ("new", new)] {
        problems.extend(broken(who, r));
    }
    if problems.is_empty() {
        if old.signal.is_some() && new.signal.is_some() {
            problems.push(BOTH_CRASHED.to_string());
        } else if let Some(step) = step_exits(run).iter().find(|s| s.both_crash()) {
            problems.push(format!("{BOTH_CRASHED} in {}", step.label()));
        }
        if !run.steps.is_empty() {
            // Every step has its exit status in the output, so the step that differs is named.
            let (found, first) = super::steps::problems(run, opts);
            problems.extend(found);
            diff = first;
        } else {
            if (old.code, old.signal) != (new.code, new.signal) {
                problems.push(format!(
                    "exit status differs: old {}, new {}",
                    exit_name(old),
                    exit_name(new)
                ));
            }
            for (stream, a, b) in compared(run, opts) {
                if let Some(d) = difference(stream, a, b, opts) {
                    problems.push(format!("{stream} {}", d.differs()));
                    diff.get_or_insert(d);
                }
            }
        }
        for d in files.diffs.iter().take(FILES_SHOWN) {
            problems.push(format!("`{}` {}", d.path, d.text));
        }
        if files.diffs.len() > FILES_SHOWN {
            let more = files.diffs.len() - FILES_SHOWN;
            problems.push(format!("{more} more files differ (--json lists them)"));
        }
        diff = diff.or_else(|| files.diffs.iter().find_map(|d| d.first_diff.clone()));
    }
    problems.extend(run.changes.iter().cloned());
    (problems, diff)
}

/// Where stderr differs when the contract doesn't compare it. The rules apply, so this is what the
/// case would fail with if it did.
pub(super) fn stderr_left_out(run: &CaseRun, opts: &DiffOptions) -> Option<FirstDiff> {
    let ran = [("old", &run.old), ("new", &run.new)]
        .iter()
        .all(|(who, r)| broken(who, r).is_none());
    if opts.compare_stderr || !ran {
        return None;
    }
    let opts = &*counted(run, opts);
    difference("stderr", &run.old.stderr, &run.new.stderr, opts)
}

/// The outputs under comparison: name, old, new. Stdout first.
pub(super) fn compared<'a>(
    run: &'a CaseRun,
    opts: &DiffOptions,
) -> Vec<(&'static str, &'a [u8], &'a [u8])> {
    let mut streams = vec![("stdout", &run.old.stdout[..], &run.new.stdout[..])];
    if opts.compare_stderr {
        streams.push(("stderr", &run.old.stderr[..], &run.new.stderr[..]));
    }
    streams
}

/// One output under comparison: name, old, new.
pub(super) type Printed<'a> = (&'static str, Cow<'a, [u8]>, Cow<'a, [u8]>);

/// The outputs under comparison as the programs printed them, for what asks whether anything was
/// compared: the lines that name the steps are ours, and prove nothing.
pub(super) fn printed<'a>(run: &'a CaseRun, opts: &DiffOptions) -> Vec<Printed<'a>> {
    let mut streams = vec![("stdout", run.old.printed(), run.new.printed())];
    if opts.compare_stderr {
        streams.push(("stderr", run.old.printed_err(), run.new.printed_err()));
    }
    streams
}
