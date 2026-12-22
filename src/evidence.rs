//! How much a match in `cargo riir diff` proves.
//!
//! `replace`, `float_tolerance` and `ignore_trailing_whitespace` let outputs match that are not the
//! same. That is their job, and also how a contract ends up comparing nothing. So the report says
//! which matches needed each rule, and small changes are planted in the outputs, in memory, to see
//! whether the comparison would notice a wrong port at all.

use crate::diff::{DiffOptions, Written, first_diff, prepare};
use serde::Serialize;

/// Changes planted per case, spread over the output.
const PLANTED: usize = 16;

/// Larger outputs are not checked: each planted change compares the whole output again.
const MAX_CHECKED: usize = 1 << 20;

/// Files checked per case.
const FILES_CHECKED: usize = 8;

/// Something in the contract that lets different outputs match.
#[derive(Debug, Clone, Serialize)]
pub struct Rule {
    pub rule: String,
    /// Matches that would be differences without this rule.
    pub needed_by: usize,
}

/// One-character changes to the old output, compared under the same rules.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Planted {
    pub cases: usize,
    pub tried: usize,
    pub noticed: usize,
    /// Cases where not one change was noticed: the rules hide the whole output.
    pub blind: Vec<String>,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct Comparison {
    /// What is compared besides the exit code.
    pub streams: Vec<&'static str>,
    /// Empty when outputs must be identical.
    pub rules: Vec<Rule>,
    /// Matches whose outputs are not byte for byte the same.
    pub inexact: usize,
    /// Of those, the ones that need a rule but no rule in particular: two of them cover each other.
    pub overlapping: usize,
    /// `None` when no rule could hide a change.
    pub planted: Option<Planted>,
    /// The same for the files the programs wrote. Here `cases` counts files, and `blind` says
    /// which file of which case.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub planted_files: Option<Planted>,
}

impl Comparison {
    /// One line on what a match means here.
    pub fn text(&self) -> String {
        let what = match self.streams.split_last() {
            Some((last, [])) => format!("exit code and {last}"),
            Some((last, rest)) => format!("exit code, {} and {last}", rest.join(", ")),
            None => "exit code".to_string(),
        };
        if self.rules.is_empty() {
            return format!("{what}, byte for byte");
        }
        let mut rules: Vec<String> = self
            .rules
            .iter()
            .map(|r| format!("{} ({})", r.rule, r.needed_by))
            .collect();
        if self.overlapping > 0 {
            rules.push(format!("any one of several ({})", self.overlapping));
        }
        format!(
            "{what}, loosened: {} match(es) are not byte for byte. Needed by: {}",
            self.inexact,
            rules.join(", ")
        )
    }

    /// What the planted changes showed, when there is something to say.
    pub fn planted_text(&self) -> Option<String> {
        let outputs = self
            .planted
            .as_ref()
            .and_then(|p| p.text("outputs", "case(s)"));
        let files = self
            .planted_files
            .as_ref()
            .and_then(|p| p.text("files", "file(s)"));
        match (outputs, files) {
            (Some(outputs), Some(files)) => Some(format!("{outputs}. {files}")),
            (outputs, files) => outputs.or(files),
        }
    }

    /// The rules hide every output there was to compare, or every file.
    pub fn all_blind(&self) -> bool {
        [&self.planted, &self.planted_files]
            .into_iter()
            .flatten()
            .any(|p| p.cases > 0 && p.blind.len() == p.cases)
    }
}

impl Planted {
    fn text(&self, what: &str, unit: &str) -> Option<String> {
        if self.tried == 0 {
            return None;
        }
        let mut text = format!(
            "{} of {} one-character changes planted in the {what} were noticed",
            self.noticed, self.tried
        );
        if !self.blind.is_empty() {
            const SHOWN: usize = 3;
            let more = self.blind.len().saturating_sub(SHOWN);
            text.push_str(&format!(
                ". None in {} {unit}, so nothing in them is really compared: {}{}",
                self.blind.len(),
                self.blind[..self.blind.len().min(SHOWN)].join(", "),
                if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                }
            ));
        }
        Some(text)
    }

    /// Plant changes in one output that matched, and see whether the comparison notices.
    fn plant(&mut self, name: String, old: &[u8], new: &[u8], opts: &DiffOptions) {
        let spots = spots(old);
        if old.len() > MAX_CHECKED || spots.is_empty() {
            return;
        }
        let noticed = spots
            .iter()
            .filter(|(at, len, with)| {
                let mut changed = old.to_vec();
                changed.splice(*at..at + len, [*with]);
                !same(&changed, new, opts)
            })
            .count();
        self.cases += 1;
        self.tried += spots.len();
        self.noticed += noticed;
        if noticed == 0 {
            self.blind.push(name);
        }
    }
}

/// Collects the evidence of each matching case.
pub(crate) struct Collector<'a> {
    opts: &'a DiffOptions,
    /// The options without one of the rules, in the order of `report.rules`.
    without: Vec<DiffOptions>,
    /// Matches that needed each of the rules for files, in the order of [`FileRules::names`].
    ///
    /// [`FileRules::names`]: crate::diff::FileRules::names
    files_needed: Vec<usize>,
    report: Comparison,
}

impl<'a> Collector<'a> {
    /// `files`: whether the programs write files that get compared.
    pub(crate) fn new(opts: &'a DiffOptions, files: bool) -> Self {
        let mut rules = Vec::new();
        let mut without = Vec::new();
        let mut add = |rule: String, opts: DiffOptions| {
            rules.push(Rule { rule, needed_by: 0 });
            without.push(opts);
        };
        for (i, (pattern, _)) in opts.replace.iter().enumerate() {
            let mut fewer = opts.clone();
            fewer.replace.remove(i);
            add(format!("replace `{pattern}`"), fewer);
        }
        if let Some(tolerance) = opts.float_tolerance {
            add(
                format!("float_tolerance {tolerance:e}"),
                DiffOptions {
                    float_tolerance: None,
                    ..opts.clone()
                },
            );
        }
        if opts.ignore_trailing_whitespace {
            add(
                "ignore_trailing_whitespace".to_string(),
                DiffOptions {
                    ignore_trailing_whitespace: false,
                    ..opts.clone()
                },
            );
        }
        let mut streams = vec!["stdout"];
        if opts.compare_stderr {
            streams.push("stderr");
        }
        if files {
            streams.push("files");
        }
        // Trailing whitespace can't hide a letter or a digit: nothing to plant.
        let can_hide = !opts.replace.is_empty() || opts.float_tolerance.is_some();
        Collector {
            opts,
            without,
            files_needed: vec![0; opts.files.names().len()],
            report: Comparison {
                streams,
                rules,
                inexact: 0,
                overlapping: 0,
                planted: can_hide.then(Planted::default),
                planted_files: (can_hide && files).then(Planted::default),
            },
        }
    }

    /// A case that matched. `streams` are the (old, new) pairs compared, stdout first; `files`, what
    /// the programs wrote, when the contract compares that.
    pub(crate) fn matched(
        &mut self,
        name: &str,
        streams: &[(&[u8], &[u8])],
        files: Option<&Written<'_>>,
        generated: bool,
    ) {
        let exact = files.is_none_or(Written::exact);
        if !exact || streams.iter().any(|(old, new)| old != new) {
            self.report.inexact += 1;
            self.count_rules(streams, files);
        }
        if generated {
            return;
        }
        if let (Some(planted), Some((old, new))) = (&mut self.report.planted, streams.first()) {
            planted.plant(name.to_string(), old, new, self.opts);
        }
        if let (Some(_), Some(files)) = (&self.report.planted, files) {
            for (path, old, new) in files.sample_texts(FILES_CHECKED, MAX_CHECKED as u64) {
                let planted = self.report.planted_files.get_or_insert_default();
                planted.plant(format!("{name} (`{path}`)"), &old, &new, self.opts);
            }
        }
    }

    /// The programs edited their input, which the contract does not have to announce.
    pub(crate) fn compares_files(&mut self) {
        if !self.report.streams.contains(&"files") {
            self.report.streams.push("files");
        }
    }

    /// Which rules this match needed.
    fn count_rules(&mut self, streams: &[(&[u8], &[u8])], files: Option<&Written<'_>>) {
        let mut needed: Vec<bool> = self
            .without
            .iter()
            .map(|opts| streams.iter().any(|(old, new)| !same(old, new, opts)))
            .collect();
        // One file at a time: they can be large.
        for (_, old, new) in files.iter().flat_map(|f| f.loose_texts()) {
            for (needed, opts) in needed.iter_mut().zip(&self.without) {
                *needed = *needed || !same(&old, &new, opts);
            }
        }
        let for_files = files.is_some_and(|f| !f.needs.is_empty());
        let overlap = !for_files && !needed.contains(&true);
        self.report.overlapping += usize::from(overlap);
        for (rule, needed) in self.report.rules.iter_mut().zip(needed) {
            rule.needed_by += usize::from(needed);
        }
        for (i, count) in self.files_needed.iter_mut().enumerate() {
            *count += usize::from(files.is_some_and(|f| f.needs.contains(&i)));
        }
    }

    pub(crate) fn finish(self) -> Comparison {
        let mut report = self.report;
        let files = self.opts.files.names().into_iter().zip(self.files_needed);
        // What the contract asks for is always listed; the rest, when it hid something.
        let asked = |i: usize| {
            i < self.opts.files.ignore.len()
                || (i == self.opts.files.ignore.len() && self.opts.files.ignore_permissions)
        };
        report.rules.extend(
            files
                .enumerate()
                .filter(|(i, (_, needed_by))| asked(*i) || *needed_by > 0)
                .map(|(_, (rule, needed_by))| Rule { rule, needed_by }),
        );
        report
    }
}

fn same(old: &[u8], new: &[u8], opts: &DiffOptions) -> bool {
    first_diff(
        "",
        &prepare(old, opts),
        &prepare(new, opts),
        opts.float_tolerance,
    )
    .is_none()
}

/// Where to plant changes: letters and digits spread evenly over the output, as (offset, length,
/// what to put there). A digit stays a digit, so a mask such as `\d+` treats it like any other.
fn spots(output: &[u8]) -> Vec<(usize, usize, u8)> {
    let mut all = Vec::new();
    let mut offset = 0;
    for chunk in output.utf8_chunks() {
        for (i, c) in chunk.valid().char_indices() {
            let with = match c {
                '0'..='4' => c as u8 + 5,
                '5'..='9' => c as u8 - 5,
                'x' => b'y',
                c if c.is_alphanumeric() => b'x',
                _ => continue,
            };
            all.push((offset + i, c.len_utf8(), with));
        }
        offset += chunk.valid().len() + chunk.invalid().len();
    }
    let n = all.len().min(PLANTED);
    (0..n).map(|i| all[i * all.len() / n]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use regex::bytes::Regex;

    fn options(replace: &[&str], float_tolerance: Option<f64>) -> DiffOptions {
        DiffOptions {
            replace: replace
                .iter()
                .map(|p| (Regex::new(p).unwrap(), "_".to_string()))
                .collect(),
            float_tolerance,
            ..DiffOptions::default()
        }
    }

    fn compare(opts: &DiffOptions, cases: &[(&str, &str)]) -> Comparison {
        let mut c = Collector::new(opts, false);
        for (i, (old, new)) in cases.iter().enumerate() {
            assert!(same(old.as_bytes(), new.as_bytes(), opts), "{old} {new}");
            c.matched(
                &format!("case {i}"),
                &[(old.as_bytes(), new.as_bytes())],
                None,
                false,
            );
        }
        c.finish()
    }

    #[test]
    fn exact_comparisons_say_so() {
        let c = compare(&options(&[], None), &[("a", "a")]);
        assert_eq!(c.text(), "exit code and stdout, byte for byte");
        let stderr = DiffOptions {
            compare_stderr: true,
            ..options(&[], None)
        };
        assert_eq!(
            compare(&stderr, &[]).text(),
            "exit code, stdout and stderr, byte for byte"
        );
        assert!(c.planted.is_none() && c.planted_text().is_none() && !c.all_blind());
    }

    #[test]
    fn counts_the_matches_that_needed_each_rule() {
        let opts = options(&[r"\d+ ms", "unused"], Some(1e-3));
        let c = compare(
            &opts,
            &[
                ("same", "same"),
                ("took 5 ms", "took 9 ms"),
                ("pi 3.14159", "pi 3.14160"),
                ("5 ms 3.14159", "9 ms 3.14160"),
            ],
        );
        let needed: Vec<usize> = c.rules.iter().map(|r| r.needed_by).collect();
        assert_eq!((c.inexact, needed), (3, vec![2, 0, 2]));
        assert!(c.text().contains(r"replace `\d+ ms` (2)"), "{}", c.text());
        assert!(
            c.text().contains("float_tolerance 1e-3 (2)"),
            "{}",
            c.text()
        );
    }

    #[test]
    fn rules_that_cover_each_other_are_not_called_unneeded() {
        let c = compare(&options(&[r"\d", "t=."], None), &[("t=1 a", "t=2 a")]);
        assert_eq!((c.inexact, c.overlapping), (1, 1));
        assert!(
            c.text().ends_with("(0), any one of several (1)"),
            "{}",
            c.text()
        );
    }

    #[test]
    fn notices_masks_that_hide_everything() {
        let c = compare(&options(&["(?s).+"], None), &[("one", "two"), ("1", "2")]);
        let p = c.planted.as_ref().unwrap();
        assert_eq!((p.cases, p.noticed, p.blind.len()), (2, 0, 2));
        assert!(c.all_blind());
        assert!(c.planted_text().unwrap().contains("None in 2 case(s)"));

        // A mask that covers part of the output is fine, and one blind case is not all of them.
        let c = compare(
            &options(&[r"\d+"], None),
            &[("took 5 ms", "took 7 ms"), ("12", "34")],
        );
        let p = c.planted.as_ref().unwrap();
        assert_eq!(p.blind, ["case 1"]);
        // t, o, o, k, m and s; not the 5, nor the two digits of the other case.
        assert_eq!((p.tried, p.noticed), (9, 6));
        assert!(!c.all_blind());
    }

    #[test]
    fn plants_changes_in_any_text() {
        assert!(spots(b" \n--\n").is_empty());
        assert_eq!(spots("é9".as_bytes()), [(0, 2, b'x'), (2, 1, b'4')]);
        assert_eq!(spots(b"\xffx"), [(1, 1, b'y')]);
        let long = spots("abc ".repeat(1000).as_bytes());
        assert_eq!(long.len(), PLANTED);
        assert!(long.last().unwrap().0 > 3000);
    }
}
