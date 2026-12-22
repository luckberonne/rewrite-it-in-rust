//! How much a match in `cargo riir diff` proves.
//!
//! `replace`, `float_tolerance`, `ignore_trailing_whitespace` and `[[diff.compare]]` let outputs match
//! that are not the same. That is their job, and also how a contract ends up comparing nothing. So the report says
//! which matches needed each rule, and small changes are planted in the outputs, in memory, to see
//! whether the comparison would notice a wrong port at all.

use crate::diff::{
    CompareAs, Deviation, DiffOptions, Forgiven, Format, NO_TOLERANCE, Written, difference,
    file_output, forgiven, fully_masked, hides_all, largest_deviation, spots as spots_in,
};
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

/// One-character changes to the old outputs, compared under the same rules. In JSON, `true` and
/// `false` change into each other.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Planted {
    pub cases: usize,
    pub tried: usize,
    pub noticed: usize,
    /// Cases where the rules hide a whole output. It is named when the contract compares more
    /// than one.
    pub blind: Vec<String>,
    /// The same counts for each compared output, in the order of [`Comparison::streams`].
    pub streams: Vec<PlantedStream>,
    /// Outputs over 1 MiB, where nothing was planted.
    pub too_large: usize,
}

#[derive(Debug, Clone, Default, Serialize)]
pub struct PlantedStream {
    pub stream: &'static str,
    /// Cases where something was planted in this output…
    pub cases: usize,
    /// …and those where the rules hide all of it.
    pub hidden: usize,
    pub tried: usize,
    pub noticed: usize,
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
    /// The two numbers furthest apart that `float_tolerance` accepted.
    pub largest_deviation: Option<Deviation>,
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
            .and_then(|p| p.text("output", "case(s)"));
        let files = self
            .planted_files
            .as_ref()
            .and_then(|p| p.text("file", "file(s)"));
        match (outputs, files) {
            (Some(outputs), Some(files)) => Some(format!("{outputs}. {files}")),
            (outputs, files) => outputs.or(files),
        }
    }

    /// How much of the tolerance is in use, when something needed it.
    pub fn deviation_text(&self) -> Option<String> {
        let d = self.largest_deviation.as_ref()?;
        Some(format!(
            "largest difference accepted by float_tolerance: {:.1e}, `{}` and `{}` ({}, {} {}line {})",
            d.deviation,
            d.old,
            d.new,
            d.case,
            d.stream,
            d.path
                .as_ref()
                .map_or_else(String::new, |p| format!("{p}, ")),
            d.line
        ))
    }

    /// The rules hide all of an output that the contract compares, in every case that has it, or
    /// every file.
    pub fn all_blind(&self) -> bool {
        let streams = self.planted.iter().flat_map(|p| &p.streams);
        let files = self.planted_files.as_ref();
        streams
            .map(|s| (s.cases, s.hidden))
            .chain(files.map(|p| (p.cases, p.blind.len())))
            .any(|(cases, hidden)| cases > 0 && hidden == cases)
    }
}

impl Planted {
    /// `what` was changed, and `unit` is what `cases` counts.
    fn text(&self, what: &str, unit: &str) -> Option<String> {
        if self.tried + self.too_large == 0 {
            return None;
        }
        let mut text = format!(
            "{} of {} one-character changes planted in the {what}s were noticed",
            self.noticed, self.tried
        );
        if self.streams.len() > 1 {
            let each: Vec<String> = self
                .streams
                .iter()
                .map(|s| format!("{} {} of {}", s.stream, s.noticed, s.tried))
                .collect();
            text.push_str(&format!(" ({})", each.join(", ")));
        }
        if self.too_large > 0 {
            text.push_str(&format!(
                "; {} {what}(s) over 1 MiB not checked",
                self.too_large
            ));
        }
        if !self.blind.is_empty() {
            const SHOWN: usize = 3;
            let more = self.blind.len().saturating_sub(SHOWN);
            text.push_str(&format!(
                ". The rules hide everything in {} {unit}, so nothing there is really compared: {}{}",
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
}

/// What the changes planted in one output showed.
struct Probe {
    tried: usize,
    noticed: usize,
    /// The rules leave nothing of it to compare.
    hidden: bool,
}

impl Probe {
    /// Change an output that matched, one character at a time, and compare again. `None`: there is
    /// no letter or digit to change.
    fn new(stream: &str, old: &[u8], new: &[u8], opts: &DiffOptions) -> Option<Self> {
        let entry = opts.compare_as(stream);
        let spots = entry
            .and_then(|entry| spots_in(entry, old))
            .map_or_else(|| spots(old), spread);
        if spots.is_empty() {
            return None;
        }
        let (mut noticed, mut letters_missed) = (0, false);
        for (at, len, with) in &spots {
            let mut changed = old.to_vec();
            changed.splice(*at..at + len, with.iter().copied());
            if same(stream, &changed, new, opts) {
                letters_missed |= !with.iter().all(u8::is_ascii_digit);
            } else {
                noticed += 1;
            }
        }
        Some(Probe {
            tried: spots.len(),
            noticed,
            // `^error.*` notices a change in `error`, and accepts any text after it. `took \d+ ms`
            // covers all of its line too, but only a number fits there.
            hidden: noticed == 0
                || (letters_missed && fully_masked(old, opts))
                || entry.is_some_and(|entry| hides_all(entry, old, opts)),
        })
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
    /// Matches that needed what comes with reading an output as JSON, in the order of [`json_rules`].
    json_needed: [usize; 4],
    report: Comparison,
}

/// What reading an output as JSON forgives, whatever the paths of the contract.
fn json_rules(f: Forgiven) -> [(&'static str, bool); 4] {
    [
        ("json key order", f.key_order),
        ("json spacing", f.spacing),
        ("json string escapes", f.escapes),
        ("json number spelling", f.numbers),
    ]
}

/// The rules of the `[[diff.compare]]` entries that can be taken away, and the options without each.
fn compare_rules(opts: &DiffOptions) -> Vec<(String, DiffOptions)> {
    let mut rules = Vec::new();
    for (i, entry) in opts.compare.iter().enumerate() {
        let name = entry.format.name();
        let scope = entry.scope();
        let mut add = |rule: String, change: &dyn Fn(&mut CompareAs)| {
            let mut fewer = opts.clone();
            change(&mut fewer.compare[i]);
            rules.push((format!("{rule}{scope}"), fewer));
        };
        if entry.format == Format::SortedLines {
            add(name.to_string(), &|e| e.format = Format::Text);
        }
        for (n, path) in entry.ignore.iter().enumerate() {
            add(format!("{name} ignore `{}`", path.as_str()), &|e| {
                e.ignore.remove(n);
            });
        }
        for (n, path) in entry.unordered.iter().enumerate() {
            add(format!("{name} unordered `{}`", path.as_str()), &|e| {
                e.unordered.remove(n);
            });
        }
        if let Some(tolerance) = entry.float_tolerance {
            add(format!("{name} float_tolerance {tolerance:e}"), &|e| {
                e.float_tolerance = Some(NO_TOLERANCE);
            });
        }
    }
    rules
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
        if opts.ignore_crlf {
            add(
                "ignore_crlf".to_string(),
                DiffOptions {
                    ignore_crlf: false,
                    ..opts.clone()
                },
            );
        }
        for (rule, fewer) in compare_rules(opts) {
            add(rule, fewer);
        }
        let mut streams = vec!["stdout"];
        if opts.compare_stderr {
            streams.push("stderr");
        }
        // Trailing whitespace can't hide a letter or a digit: nothing to plant.
        let can_hide =
            !opts.replace.is_empty() || opts.float_tolerance.is_some() || !opts.compare.is_empty();
        let planted = can_hide.then(|| Planted {
            streams: streams
                .iter()
                .map(|stream| PlantedStream {
                    stream,
                    ..PlantedStream::default()
                })
                .collect(),
            ..Planted::default()
        });
        if files {
            streams.push("files");
        }
        Collector {
            opts,
            without,
            files_needed: vec![0; opts.files.names().len()],
            json_needed: [0; 4],
            report: Comparison {
                streams,
                rules,
                inexact: 0,
                overlapping: 0,
                planted,
                planted_files: (can_hide && files).then(Planted::default),
                largest_deviation: None,
            },
        }
    }

    /// A case that matched. `streams` are the (old, new) pairs compared, stdout first; `files`, what
    /// the programs wrote, when the contract compares that. `seed` is the case that a generated one
    /// was made from.
    pub(crate) fn matched(
        &mut self,
        name: &str,
        streams: &[(&[u8], &[u8])],
        files: Option<&Written<'_>>,
        seed: Option<&str>,
    ) {
        let own = self.opts.for_case(seed.unwrap_or(name));
        let opts = &*own;
        let exact = files.is_none_or(Written::exact);
        if !exact || streams.iter().any(|(old, new)| old != new) {
            self.report.inexact += 1;
            self.measure(name, streams, files, opts);
            self.count_rules(seed.unwrap_or(name), streams, files, opts);
        }
        if seed.is_none() {
            self.plant(name, streams, opts);
            self.plant_in_files(name, files, opts);
        }
    }

    /// The programs edited their input, which the contract does not have to announce.
    pub(crate) fn compares_files(&mut self) {
        if !self.report.streams.contains(&"files") {
            self.report.streams.push("files");
        }
    }

    /// Which rules this match needed. `opts` are the ones for its case, which goes by `covered_as`.
    fn count_rules(
        &mut self,
        covered_as: &str,
        streams: &[(&[u8], &[u8])],
        files: Option<&Written<'_>>,
        opts: &DiffOptions,
    ) {
        let without: Vec<_> = self
            .without
            .iter()
            .map(|opts| opts.for_case(covered_as))
            .collect();
        let mut needed = vec![false; without.len()];
        let mut json = json_rules(Forgiven::default());
        let mut look = |stream: &str, old: &[u8], new: &[u8]| {
            for (needed, opts) in needed.iter_mut().zip(&without) {
                *needed = *needed || !same(stream, old, new, opts);
            }
            if let Some(entry) = opts.compare_as(stream) {
                let found = json_rules(forgiven(entry, stream, old, new, opts));
                for (rule, found) in json.iter_mut().zip(found) {
                    rule.1 |= found.1;
                }
            }
        };
        for (stream, (old, new)) in STREAMS.into_iter().zip(streams) {
            look(stream, old, new);
        }
        // One file at a time: they can be large.
        for (path, old, new) in files.iter().flat_map(|f| f.loose_texts()) {
            look(&file_output(&path), &old, &new);
        }
        drop(without);
        let for_files = files.is_some_and(|f| !f.needs.is_empty());
        let for_json = json.iter().any(|(_, needed)| *needed);
        let overlap = !for_files && !for_json && !needed.contains(&true);
        self.report.overlapping += usize::from(overlap);
        for (rule, needed) in self.report.rules.iter_mut().zip(needed) {
            rule.needed_by += usize::from(needed);
        }
        for (count, (_, needed)) in self.json_needed.iter_mut().zip(json) {
            *count += usize::from(needed);
        }
        for (i, count) in self.files_needed.iter_mut().enumerate() {
            *count += usize::from(files.is_some_and(|f| f.needs.contains(&i)));
        }
    }

    fn plant(&mut self, name: &str, outputs: &[(&[u8], &[u8])], opts: &DiffOptions) {
        let Some(planted) = &mut self.report.planted else {
            return;
        };
        let mut hidden = Vec::new();
        let mut checked = false;
        for (stream, (old, new)) in planted.streams.iter_mut().zip(outputs) {
            if old.len() > MAX_CHECKED {
                planted.too_large += 1;
                continue;
            }
            let Some(probe) = Probe::new(stream.stream, old, new, opts) else {
                continue;
            };
            checked = true;
            stream.cases += 1;
            stream.hidden += usize::from(probe.hidden);
            planted.tried += probe.tried;
            planted.noticed += probe.noticed;
            stream.tried += probe.tried;
            stream.noticed += probe.noticed;
            if probe.hidden {
                hidden.push(stream.stream);
            }
        }
        planted.cases += usize::from(checked);
        if !hidden.is_empty() {
            planted.blind.push(if outputs.len() > 1 {
                format!("{name} ({})", hidden.join(", "))
            } else {
                name.to_string()
            });
        }
    }

    /// The same for some of the files the programs wrote.
    fn plant_in_files(&mut self, name: &str, files: Option<&Written<'_>>, opts: &DiffOptions) {
        let (Some(_), Some(files)) = (&self.report.planted, files) else {
            return;
        };
        for (path, old, new) in files.sample_texts(FILES_CHECKED, MAX_CHECKED as u64) {
            let planted = self.report.planted_files.get_or_insert_default();
            let Some(probe) = Probe::new(&file_output(&path), &old, &new, opts) else {
                continue;
            };
            planted.cases += 1;
            planted.tried += probe.tried;
            planted.noticed += probe.noticed;
            if probe.hidden {
                planted.blind.push(format!("{name} (`{path}`)"));
            }
        }
    }

    /// Keep the largest difference between numbers that the tolerance accepted.
    fn measure(
        &mut self,
        name: &str,
        streams: &[(&[u8], &[u8])],
        files: Option<&Written<'_>>,
        opts: &DiffOptions,
    ) {
        let mut look = |shown: &str, stream: &str, old: &[u8], new: &[u8]| {
            if opts.tolerance_for(stream).is_none() {
                return;
            }
            let found = largest_deviation(name, stream, old, new, opts);
            let so_far = self.report.largest_deviation.as_ref();
            if found.as_ref().map_or(0.0, |d| d.deviation) > so_far.map_or(0.0, |d| d.deviation) {
                let stream = shown.to_string();
                self.report.largest_deviation = found.map(|d| Deviation { stream, ..d });
            }
        };
        for (stream, (old, new)) in STREAMS.into_iter().zip(streams) {
            look(stream, stream, old, new);
        }
        for (path, old, new) in files.iter().flat_map(|f| f.loose_texts()) {
            look(&format!("`{path}`"), &file_output(&path), &old, &new);
        }
    }

    pub(crate) fn finish(self) -> Comparison {
        let mut report = self.report;
        let json: Vec<Rule> = json_rules(Forgiven::default())
            .into_iter()
            .zip(self.json_needed)
            .filter(|(_, needed_by)| *needed_by > 0)
            .map(|((rule, _), needed_by)| Rule {
                rule: rule.to_string(),
                needed_by,
            })
            .collect();
        // The contract asked for it, so it is listed even if nothing needed it.
        let asked = self.opts.compare.iter().any(|c| c.format == Format::Json);
        if json.is_empty() && asked {
            report.rules.push(Rule {
                rule: "json".to_string(),
                needed_by: 0,
            });
        }
        report.rules.extend(json);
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

/// The streams that [`Collector::matched`] gets, in order.
const STREAMS: [&str; 2] = ["stdout", "stderr"];

fn same(stream: &str, old: &[u8], new: &[u8], opts: &DiffOptions) -> bool {
    difference(stream, old, new, opts).is_none()
}

/// A change to plant: offset, length, and what to put there.
pub(crate) type Change = (usize, usize, &'static [u8]);

/// Where to plant changes: the letters and digits of a text.
fn spots(output: &[u8]) -> Vec<Change> {
    let mut all = Vec::new();
    let mut offset = 0;
    for chunk in output.utf8_chunks() {
        for (i, c) in chunk.valid().char_indices() {
            if let Some(with) = other_character(c) {
                all.push((offset + i, c.len_utf8(), with));
            }
        }
        offset += chunk.valid().len() + chunk.invalid().len();
    }
    spread(all)
}

/// Some of the changes, evenly over the output.
fn spread(all: Vec<Change>) -> Vec<Change> {
    let n = all.len().min(PLANTED);
    (0..n).map(|i| all[i * all.len() / n]).collect()
}

/// What to put instead of a letter or a digit. A digit stays a digit, so a mask such as `\d+` treats
/// it like any other, and never becomes a 0: `05` is not a number in JSON.
pub(crate) fn other_character(c: char) -> Option<&'static [u8]> {
    Some(match c {
        '0' => b"5",
        '1' => b"6",
        '2' => b"7",
        '3' => b"8",
        '4' => b"9",
        '5' | '6' => b"1",
        '7' => b"2",
        '8' => b"3",
        '9' => b"4",
        'x' => b"y",
        c if c.is_alphanumeric() => b"x",
        _ => return None,
    })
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
            assert!(
                same("stdout", old.as_bytes(), new.as_bytes(), opts),
                "{old} {new}"
            );
            c.matched(
                &format!("case {i}"),
                &[(old.as_bytes(), new.as_bytes())],
                None,
                None,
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
    fn reports_the_largest_difference_a_tolerance_accepted() {
        let opts = options(&[r"\d+ ms"], Some(1e-3));
        let c = compare(
            &opts,
            &[
                ("0.5", "0.5"),
                // Masked, an integer against its decimal, and equal numbers are no deviation.
                ("5 ms 3 0.5", "900 ms 3.0 0.50"),
                ("a\n1000.0 2.0", "a\n1000.1 2.001"),
                ("3.14159", "3.14160"),
            ],
        );
        let d = c.largest_deviation.as_ref().unwrap();
        assert_eq!((&d.old[..], &d.new[..], d.line), ("2.0", "2.001", 2));
        assert_eq!(
            c.deviation_text().unwrap(),
            "largest difference accepted by float_tolerance: 5.0e-4, `2.0` and `2.001` \
             (case 2, stdout line 2)"
        );
        // Nothing to say when the outputs are equal, or when no tolerance is involved.
        assert!(
            compare(&opts, &[("3 0.5", "3 0.5")])
                .deviation_text()
                .is_none()
        );
        let masked = compare(&options(&["[0-9.]+"], None), &[("0.5", "0.6")]);
        assert!(masked.largest_deviation.is_none());
    }

    #[test]
    fn notices_masks_that_hide_everything() {
        let c = compare(&options(&["(?s).+"], None), &[("one", "two"), ("1", "2")]);
        let p = c.planted.as_ref().unwrap();
        assert_eq!((p.cases, p.noticed, p.blind.len()), (2, 0, 2));
        assert!(c.all_blind());
        assert!(
            c.planted_text()
                .unwrap()
                .contains("hide everything in 2 case(s)")
        );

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
    fn notices_masks_that_hide_one_of_the_outputs() {
        let opts = DiffOptions {
            compare_stderr: true,
            ..options(&["(?m)^(bad|pan).*$"], None)
        };
        let compare = |cases: &[(&str, &str)]| {
            let mut c = Collector::new(&opts, false);
            for (i, (stdout, stderr)) in cases.iter().enumerate() {
                let stdout = stdout.as_bytes();
                let streams = [(stdout, stdout), (stderr.as_bytes(), &b"panicked"[..])];
                c.matched(&format!("case {i}"), &streams, None, None);
            }
            c.finish()
        };
        // Alone, or next to a stdout that is compared.
        let c = compare(&[("", "bad line 3")]);
        assert!(c.all_blind());
        assert_eq!(c.planted.unwrap().blind, ["case 0 (stderr)"]);
        let c = compare(&[("ab", "bad line 3"), ("cd", "bad line 4")]);
        assert!(c.all_blind());
        let text = c.planted_text().unwrap();
        assert!(
            text.starts_with(
                "10 of 20 one-character changes planted in the outputs were noticed \
                 (stdout 4 of 4, stderr 6 of 16). The rules hide everything in 2 case(s)"
            ),
            "{text}"
        );
        // A mask that only takes a number still compares the words around it.
        let took = options(&[r"took \d+ ms"], None);
        let mut c = Collector::new(&took, false);
        c.matched("case", &[(b"took 5 ms", b"took 7 ms")], None, None);
        assert!(!c.finish().all_blind());
        // One case where something of stderr is left is not all of them.
        let c = compare(&[("ab", "bad line 3"), ("cd", "panicked\nline 3")]);
        assert_eq!(c.planted.as_ref().unwrap().blind, ["case 0 (stderr)"]);
        assert!(!c.all_blind());
    }

    #[test]
    fn says_when_an_output_is_too_large_to_check() {
        let large = "a".repeat(MAX_CHECKED + 1);
        let c = compare(&options(&["(?s).+"], None), &[(&large, "b")]);
        let text = c.planted_text().unwrap();
        assert!(
            text.contains("1 output(s) over 1 MiB not checked"),
            "{text}"
        );
    }

    #[test]
    fn plants_changes_in_any_text() {
        assert!(spots(b" \n--\n").is_empty());
        assert_eq!(spots("é9".as_bytes()), [(0, 2, &b"x"[..]), (2, 1, b"4")]);
        assert_eq!(spots(b"\xffx"), [(1, 1, &b"y"[..])]);
        let long = spots("abc ".repeat(1000).as_bytes());
        assert_eq!(long.len(), PLANTED);
        assert!(long.last().unwrap().0 > 3000);
    }
}
