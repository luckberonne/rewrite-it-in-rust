//! The mask for the part of an output that changes between runs.
//!
//! When a program answers differently from one run to the next, the change is either a bug (a race, a
//! hash map in the output) or something nobody promised (a timestamp, a pid). For the second kind, the
//! report prints the `[[diff.replace]]` entry that masks exactly that part. It is never applied, and
//! there is none for a number or a word that just changed: that is how a race looks.

mod pattern;

use super::DiffOptions;
use super::compare::{first_diff, prepare, show_line};
use super::exec::RunOutput;
use super::mask::{Mask as Applied, Side};
use pattern::{escape, value_pattern};
use regex::bytes::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;
use std::sync::LazyLock;

/// Longer outputs get no suggestion: every changed line is searched, and the whole compared again.
const MAX_SEARCHED: usize = 1 << 20;

/// The same mask next to more labels than this is suggested once, without a label.
const MAX_LABELS: usize = 2;

/// An output that needs more entries than this has no clear part that changes.
const MAX_ENTRIES: usize = 8;

/// A `[[diff.replace]]` entry that would make a program's runs agree.
#[derive(Debug, Clone, Serialize)]
pub struct SuggestedReplace {
    pub pattern: String,
    pub with: String,
    /// The first case where the change was seen, and what changed into what.
    pub case: String,
    pub first: String,
    pub later: String,
    /// The one case where the change was seen, when it was only one: the entry covers just that.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_case: Option<String>,
    /// The one output where it was seen, `stdout` or `stderr`, when it was only one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub only_output: Option<String>,
}

impl SuggestedReplace {
    /// The entry to paste into `riir.toml`.
    pub fn toml(&self) -> String {
        let mut entry = format!(
            "[[diff.replace]]\npattern = {}\nwith = {}\n",
            toml::Value::from(self.pattern.as_str()),
            toml::Value::from(self.with.as_str())
        );
        for (key, value) in [("case", &self.only_case), ("output", &self.only_output)] {
            if let Some(value) = value {
                entry.push_str(&format!("{key} = {}\n", toml::Value::from(value.as_str())));
            }
        }
        entry
    }
}

/// What a changed piece of text is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Uuid,
    Timestamp,
    TempPath,
    Address,
    Duration,
    Pid,
}

impl Kind {
    fn placeholder(self) -> &'static str {
        match self {
            Kind::Uuid => "<uuid>",
            Kind::Timestamp => "<timestamp>",
            Kind::TempPath => "<temp>",
            Kind::Address => "<address>",
            Kind::Duration => "<duration>",
            Kind::Pid => "<pid>",
        }
    }
}

/// A piece of a line that is known to change between runs.
struct Volatile {
    kind: Kind,
    /// Where the text that gave it away starts: `pid ` in `pid 41`.
    from: usize,
    value: Range<usize>,
}

/// One change that a mask would cover.
#[derive(Debug, Clone)]
pub(super) struct Mask {
    /// The cases where it was seen, in order.
    cases: Vec<String>,
    /// The outputs where it was seen: `stdout` or `stderr`.
    outputs: Vec<&'static str>,
    kind: Kind,
    /// The text just before the value, when it names it: `took `, `"pid": `.
    label: String,
    value: String,
    first: String,
    later: String,
}

impl Mask {
    fn pattern(&self) -> String {
        format!("{}{}", escape(&self.label), self.value)
    }

    fn with(&self) -> String {
        // `$` starts a capture group in a replacement.
        let label = self.label.replace('$', "$$");
        format!("{label}{}", self.kind.placeholder())
    }

    /// There is something for this mask in what a program printed.
    pub(super) fn covers(&self, output: &RunOutput, opts: &DiffOptions) -> bool {
        let Ok(pattern) = Regex::new(&self.pattern()) else {
            return false;
        };
        let found = |name, stream: &[u8]| {
            prepare(stream, name, Side::Old, opts)
                .iter()
                .any(|l| pattern.is_match(l))
        };
        found("stdout", &output.stdout) || (opts.compare_stderr && found("stderr", &output.stderr))
    }
}

/// Everything that is known to change. At the same place, the first alternative wins. The group is the
/// part to mask, and its name says what it is; what is around it only identifies it.
static FINDER: LazyLock<Regex> = LazyLock::new(|| {
    let day = "(?:Mon|Tue|Wed|Thu|Fri|Sat|Sun)";
    let month = "(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)";
    let clock = r"\d{1,2}:\d{2}:\d{2}(?:[.,]\d+)?";
    let number = r"\d+(?:\.\d+)?(?:[eE][-+]?\d+)?";
    let unit = "(?:ns|µs|μs|us|ms|secs?|seconds?|milliseconds?|microseconds?|minutes?|mins?|s)";
    let alternatives = [
        r"\b(?P<uuid>[0-9a-fA-F]{8}-(?:[0-9a-fA-F]{4}-){3}[0-9a-fA-F]{12})\b".to_string(),
        // Dates with a time: ISO 8601, `date`, HTTP and mail headers, syslog, 20260131T101112Z.
        r"\b(?P<time_iso>\d{4}[-/]\d{2}[-/]\d{2}[T ]\d{2}:\d{2}(?::\d{2}(?:[.,]\d+)?)?(?:Z\b| ?[-+]\d{2}:?\d{2}\b)?)".to_string(),
        format!(r"\b(?P<time_ctime>{day} {month} [ \d]\d {clock}(?: [A-Z]{{3,4}})? \d{{4}})\b"),
        format!(r"\b(?P<time_http>{day}, \d{{2}} {month} \d{{4}} {clock} (?:[-+]\d{{4}}|[A-Z]{{3}}\b))"),
        format!(r"\b(?P<time_syslog>{month} [ \d]\d {clock})\b"),
        r"\b(?P<time_compact>20\d{6}[T_-]?\d{6}Z?)\b".to_string(),
        format!(r"\b(?P<time_clock>{clock})\b"),
        // Seconds since 1970 (or milli, micro, nanoseconds), for the years 2020 to 2033.
        r"\b(?P<time_epoch>1[6-9]\d{8}(?:\.\d+|(?:\d{3}){1,3})?)\b".to_string(),
        r"(?P<temp_unix>(?:/private)?(?:/var/folders/[\w+-]+/[\w+-]+/T|/var/tmp|/tmp)/[\w.+/-]+)".to_string(),
        r#"\b(?P<temp_windows>[A-Za-z]:\\[^\s"']*\\Temp\\[\w.+\\-]+)"#.to_string(),
        r"\b(?P<address>0x[0-9a-fA-F]{6,16})\b".to_string(),
        r#"(?i:\b(?:pid|ppid|tid|process id|thread id)["']? ?[:=#]? ?)(?P<pid_label>\d+)\b"#.to_string(),
        r"\b[\w.-]+\[(?P<pid_syslog>\d{2,7})\]:".to_string(),
        format!(r"\b(?P<duration_unit>(?:\d+h ?)?(?:\d+m ?)?{number} ?{unit})\b"),
        format!(
            r#"(?i:(?:elapsed|duration|runtime|latency|time|took|_[num]?s|_secs?|_seconds|_millis)["']? ?[:=]? ?)(?P<duration_label>{number}(?: ?{unit})?)\b"#
        ),
    ];
    Regex::new(&alternatives.join("|")).unwrap()
});

/// The groups of [`FINDER`]: index, what it finds, and whether only a label gives it away.
static GROUPS: LazyLock<Vec<(usize, Kind, bool)>> = LazyLock::new(|| {
    let kind = |name: &str| match name.split('_').next() {
        Some("uuid") => Kind::Uuid,
        Some("time") => Kind::Timestamp,
        Some("temp") => Kind::TempPath,
        Some("address") => Kind::Address,
        Some("duration") => Kind::Duration,
        _ => Kind::Pid,
    };
    FINDER
        .capture_names()
        .enumerate()
        .filter_map(|(i, name)| name.map(|n| (i, kind(n), n.ends_with("_label"))))
        .collect()
});

/// The label in front of a value: one word and its punctuation.
static LABEL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"["']?[A-Za-z_][A-Za-z_-]*["']?(?: ?[:=#] ?| )?["'\[(]?$"#).unwrap()
});

/// The masks that would make two runs of a program agree, or none if they don't explain every
/// difference: half an explanation would hide the cause of the other half.
pub(super) fn masks(
    case: &str,
    first: &RunOutput,
    later: &RunOutput,
    opts: &DiffOptions,
) -> Vec<Mask> {
    explain(case, first, later, opts).unwrap_or_default()
}

fn explain(
    case: &str,
    first: &RunOutput,
    later: &RunOutput,
    opts: &DiffOptions,
) -> Option<Vec<Mask>> {
    // No mask hides another exit status, nor an answer that never came.
    if (first.code, first.signal) != (later.code, later.signal) || later.timed_out.is_some() {
        return None;
    }
    let mut streams = vec![("stdout", &first.stdout, &later.stdout)];
    if opts.compare_stderr {
        streams.push(("stderr", &first.stderr, &later.stderr));
    }
    if streams
        .iter()
        .any(|(_, a, b)| a.len().max(b.len()) > MAX_SEARCHED)
    {
        return None;
    }
    let seen: Vec<(&[u8], &[u8])> = streams.iter().map(|(_, a, b)| (&a[..], &b[..])).collect();
    let counted = opts.numbered(&seen);
    let opts = &*counted;
    let mut found = Vec::new();
    for (name, a, b) in &streams {
        let (a, b) = (
            prepare(a, name, Side::Old, opts),
            prepare(b, name, Side::New, opts),
        );
        if a.len() != b.len() {
            return None;
        }
        for (x, y) in a.iter().zip(&b).filter(|(x, y)| x != y) {
            found.extend(line_masks(case, name, x, y)?);
        }
    }
    let masks = distinct(found);
    if masks.len() > MAX_ENTRIES {
        return None;
    }
    let mut masked = opts.clone();
    for m in &masks {
        masked
            .replace
            .push(Applied::new(Regex::new(&m.pattern()).ok()?, m.with()));
    }
    let agree = streams.iter().all(|(name, a, b)| {
        let (a, b) = (
            prepare(a, name, Side::Old, &masked),
            prepare(b, name, Side::New, &masked),
        );
        first_diff("", &a, &b, opts.float_tolerance).is_none()
    });
    agree.then_some(masks)
}

/// Each mask once. One that appears next to many labels loses them.
fn distinct(mut masks: Vec<Mask>) -> Vec<Mask> {
    let mut labels: BTreeMap<(Kind, &str), BTreeSet<&str>> = BTreeMap::new();
    for m in &masks {
        let seen = labels.entry((m.kind, &m.value)).or_default();
        seen.insert(&m.label);
    }
    let many: Vec<bool> = masks
        .iter()
        .map(|m| labels[&(m.kind, &m.value[..])].len() > MAX_LABELS)
        .collect();
    for (m, many) in masks.iter_mut().zip(many) {
        // Nothing but its label tells a pid from any other number.
        if many && m.kind != Kind::Pid {
            m.label.clear();
        }
    }
    // The same mask seen elsewhere says where else it is needed.
    let mut each: Vec<Mask> = Vec::new();
    for m in masks {
        match each
            .iter_mut()
            .find(|e| (e.kind, e.pattern()) == (m.kind, m.pattern()))
        {
            Some(e) => {
                for case in m.cases {
                    if !e.cases.contains(&case) {
                        e.cases.push(case);
                    }
                }
                for output in m.outputs {
                    if !e.outputs.contains(&output) {
                        e.outputs.push(output);
                    }
                }
            }
            None => each.push(m),
        }
    }
    each
}

/// What changed between two lines, if all of it is known to change.
fn line_masks(case: &str, output: &'static str, a: &[u8], b: &[u8]) -> Option<Vec<Mask>> {
    let (found_a, found_b) = (volatile(a), volatile(b));
    if found_a.len() != found_b.len() {
        return None;
    }
    let mut masks = Vec::new();
    let (mut end_a, mut end_b) = (0, 0);
    for (x, y) in found_a.iter().zip(&found_b) {
        let before = a.get(end_a..x.value.start)?;
        if x.kind != y.kind || before != b.get(end_b..y.value.start)? {
            return None;
        }
        let (first, later) = (text(a, &x.value)?, text(b, &y.value)?);
        if first != later {
            masks.push(Mask {
                cases: vec![case.to_string()],
                outputs: vec![output],
                kind: x.kind,
                label: label(a, end_a, x)?,
                value: value_pattern(x.kind, first, later)?,
                first: first.to_string(),
                later: later.to_string(),
            });
        }
        (end_a, end_b) = (x.value.end, y.value.end);
    }
    (a.get(end_a..)? == b.get(end_b..)?).then_some(masks)
}

fn text<'a>(line: &'a [u8], range: &Range<usize>) -> Option<&'a str> {
    std::str::from_utf8(line.get(range.start..range.end)?).ok()
}

/// The words that name a value, looking back no further than `start`.
fn label(line: &[u8], start: usize, found: &Volatile) -> Option<String> {
    if found.kind == Kind::TempPath {
        // The directory it is in says enough.
        return Some(String::new());
    }
    let word = LABEL
        .find(line.get(start..found.value.start)?)
        .map_or(found.value.start, |m| start + m.start());
    let from = word.min(found.from).max(start);
    text(line, &(from..found.value.start)).map(str::to_string)
}

/// Every piece of a line that is known to change between runs.
fn volatile(line: &[u8]) -> Vec<Volatile> {
    let mut found = Vec::new();
    for c in FINDER.captures_iter(line) {
        let group = GROUPS
            .iter()
            .find_map(|&(i, kind, labelled)| Some((c.get(i)?, kind, labelled)));
        let (Some(whole), Some((value, kind, labelled))) = (c.get(0), group) else {
            continue;
        };
        // `took 5` and `took 5 ms in all` are durations, `took 5 steps` is not.
        let bare = value.as_bytes().last().is_some_and(u8::is_ascii_digit);
        let counts = line[value.end()..]
            .strip_prefix(b" ")
            .and_then(<[u8]>::first)
            .is_some_and(u8::is_ascii_alphabetic);
        if !(labelled && kind == Kind::Duration && bare && counts) {
            found.push(Volatile {
                kind,
                from: whole.start(),
                value: value.range(),
            });
        }
    }
    found
}

/// The one element of a list, when it has no other.
fn only<T>(list: &[T]) -> Option<&T> {
    match list {
        [one] => Some(one),
        _ => None,
    }
}

/// The entries to suggest for a whole run: each one once, with the first case that needs it.
pub(super) fn collect(found: Vec<Mask>) -> Vec<SuggestedReplace> {
    distinct(found)
        .into_iter()
        .map(|m| SuggestedReplace {
            pattern: m.pattern(),
            with: m.with(),
            case: m.cases.first().cloned().unwrap_or_default(),
            only_case: only(&m.cases).cloned(),
            only_output: only(&m.outputs).map(ToString::to_string),
            first: show_line(Some(&m.first.into_bytes())),
            later: show_line(Some(&m.later.into_bytes())),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ran(stdout: &str) -> RunOutput {
        RunOutput {
            stdout: stdout.into(),
            code: Some(0),
            spawn_error: None,
            ..RunOutput::failed(String::new())
        }
    }

    /// The suggested patterns for two runs of one program.
    fn patterns(first: &str, later: &str) -> Vec<String> {
        masks("a", &ran(first), &ran(later), &DiffOptions::default())
            .iter()
            .map(Mask::pattern)
            .collect()
    }

    #[test]
    fn masks_only_the_part_that_changed() {
        for (first, later, pattern) in [
            ("ok, took 5ms\n", "ok, took 12ms\n", r"took \d+ms"),
            (
                "elapsed: 1.50 s\n",
                "elapsed: 0.9 s\n",
                r"elapsed: \d+\.\d+ s",
            ),
            (
                "took 9.5e-05\n",
                "took 0.001\n",
                r"took \d+\.\d+(?:[eE][-+]?\d+)?",
            ),
            ("took 5ms in all", "took 6ms in all", r"took \d+ms"),
            ("in 998.1µs", "in 1.02ms", r"in \d+\.\d+ ?(?:[nµμum]s|s)"),
            ("ran 1m2.5s", "ran 1m3s", r"ran \d+m\d+(?:\.\d+)?s"),
            (
                r#"{"elapsed_ms": 12, "n": 3}"#,
                r#"{"elapsed_ms": 9, "n": 3}"#,
                r#""elapsed_ms": \d+"#,
            ),
            ("pid 41", "pid 107", r"pid \d+"),
            ("process id 41", "process id 107", r"process id \d+"),
            ("cron[411]: hi", "cron[1077]: hi", r"cron\[\d+"),
            (
                "<a at 0x7f3a2c1d5e50>",
                "<a at 0x55d0c1d5e50>",
                "at 0x[0-9a-fA-F]+",
            ),
            (
                "id=1b4e28ba-2fa1-11d2-883f-0016d3cca427",
                "id=6fa459ea-ee8a-3ca4-894e-db77e160355e",
                "id=[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}",
            ),
            (
                "at 2026-01-31T10:11:12.123Z!",
                "at 2026-01-31T10:11:12.9Z!",
                r"at \d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d+Z",
            ),
            (
                "[2026-01-31 10:11:12] x",
                "[2026-01-31 10:11:13] x",
                r"\d{4}-\d{2}-\d{2} \d{2}:\d{2}:\d{2}",
            ),
            (
                "Sat Jan 31 23:59:59 2026",
                "Sun Feb  1 00:00:00 2026",
                r"[A-Z][a-z]{2} [A-Z][a-z]{2} [ \d]\d \d{2}:\d{2}:\d{2} \d{4}",
            ),
            (
                "Date: Sat, 31 Jan 2026 23:59:59 GMT",
                "Date: Sun, 01 Feb 2026 00:00:00 GMT",
                r"Date: [A-Z][a-z]{2}, \d{2} [A-Z][a-z]{2} \d{4} \d{2}:\d{2}:\d{2} GMT",
            ),
            ("t=1769854272", "t=1769854273", r"t=\d{10}"),
            ("lap 9:59:59", "lap 10:00:00", r"lap \d+:\d+:\d+"),
            (
                "wrote /tmp/app/tmpab1/out.txt",
                "wrote /tmp/app/tmpzz9/out.txt",
                r"/tmp/app/[\w.+-]+",
            ),
            (
                r"wrote C:\Users\me\AppData\Local\Temp\a1",
                r"wrote C:\Users\me\AppData\Local\Temp\b2",
                r"C:\\Users\\me\\AppData\\Local\\Temp\\[\w.+-]+",
            ),
        ] {
            assert_eq!(patterns(first, later), [pattern], "{first} {later}");
        }
    }

    #[test]
    fn a_result_that_changes_gets_no_mask() {
        for (first, later) in [
            ("total 5", "total 7"),
            ("a b", "b a"),
            ("took 5 steps", "took 6 steps"),
            ("x\ny\n", "x\n"),
            // Half of it is a timestamp; the other half is why it fails.
            ("took 5ms, total 5", "took 6ms, total 7"),
            ("took 5ms", "took 5s, again"),
            ("deadbeef", "deadbee0"),
            ("/tmp/a/b", "/tmp/a"),
            ("\u{fffd}", "?"),
        ] {
            assert!(patterns(first, later).is_empty(), "{first} {later}");
        }
        assert!(line_masks("a", "stdout", b"\xff 5ms", b"\xfe 5ms").is_none());
    }

    #[test]
    fn many_labels_become_one_mask() {
        let first = "parse 1ms\nsort 2ms\nprint 3ms\npid 5\ntid 6\nppid 7\n";
        let later = "parse 4ms\nsort 5ms\nprint 6ms\npid 6\ntid 7\nppid 8\n";
        assert_eq!(
            patterns(first, later),
            [r"\d+ms", r"pid \d+", r"tid \d+", r"ppid \d+"]
        );
        let run =
            |case: &str, a: &str, b: &str| masks(case, &ran(a), &ran(b), &DiffOptions::default());
        let found = collect(
            [
                run("one", "parse 1ms", "parse 2ms"),
                run("two", "parse 1ms", "parse 3ms"),
                run("three", "pid 1", "pid 2"),
            ]
            .concat(),
        );
        let seen: Vec<_> = found.iter().map(|s| (&s.case[..], &s.with[..])).collect();
        assert_eq!(seen, [("one", "parse <duration>"), ("three", "pid <pid>")]);
    }

    #[test]
    fn the_snippet_is_a_contract_that_masks_the_change() {
        let first = "{\"it's\": \"/tmp/a\", \"pid\": 4, \"at\": \"2026-01-31 10:11:12\"}\n";
        let later = "{\"it's\": \"/tmp/b\", \"pid\": 5, \"at\": \"2026-01-31 10:11:13\"}\n";
        let found = masks("a", &ran(first), &ran(later), &DiffOptions::default());
        let snippet: String = collect(found).iter().map(SuggestedReplace::toml).collect();
        let opts = crate::contract::parse(&format!("[diff]\n{snippet}"), "/p".into()).unwrap();
        assert_eq!(opts.replace.len(), 3, "{snippet}");
        assert_eq!(
            prepare(first.as_bytes(), "stdout", Side::Old, &opts),
            prepare(later.as_bytes(), "stdout", Side::Old, &opts)
        );
        // The rest is still compared.
        assert_ne!(
            prepare(
                first.replace("it's", "its").as_bytes(),
                "stdout",
                Side::Old,
                &opts
            ),
            prepare(later.as_bytes(), "stdout", Side::Old, &opts)
        );
    }
}
