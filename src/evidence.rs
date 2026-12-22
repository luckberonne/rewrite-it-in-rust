//! How much a match in `cargo riir diff` proves.
//!
//! `replace`, `float_tolerance` and `ignore_trailing_whitespace` let outputs match that are not the
//! same. That is their job, and also how a contract ends up comparing nothing. So the report says
//! which matches needed each rule, and small changes are planted in the outputs, in memory, to see
//! whether the comparison would notice a wrong port at all.

use crate::diff::{Deviation, DiffOptions, first_diff, fully_masked, largest_deviation, prepare};
use serde::Serialize;

/// Changes planted per case, spread over the output.
const PLANTED: usize = 16;

/// Larger outputs are not checked: each planted change compares the whole output again.
const MAX_CHECKED: usize = 1 << 20;

/// Something in the contract that lets different outputs match.
#[derive(Debug, Clone, Serialize)]
pub struct Rule {
    pub rule: String,
    /// Matches that would be differences without this rule.
    pub needed_by: usize,
}

/// One-character changes to the old outputs, compared under the same rules.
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
    /// The two numbers furthest apart that `float_tolerance` accepted.
    pub largest_deviation: Option<Deviation>,
}

impl Comparison {
    /// One line on what a match means here.
    pub fn text(&self) -> String {
        let what = match self.streams[..] {
            [first, second] => format!("exit code, {first} and {second}"),
            _ => format!("exit code and {}", self.streams.join(", ")),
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
        let p = self
            .planted
            .as_ref()
            .filter(|p| p.tried + p.too_large > 0)?;
        let mut text = format!(
            "{} of {} one-character changes planted in the outputs were noticed",
            p.noticed, p.tried
        );
        if p.streams.len() > 1 {
            let each: Vec<String> = p
                .streams
                .iter()
                .map(|s| format!("{} {} of {}", s.stream, s.noticed, s.tried))
                .collect();
            text.push_str(&format!(" ({})", each.join(", ")));
        }
        if p.too_large > 0 {
            text.push_str(&format!(
                "; {} output(s) over 1 MiB not checked",
                p.too_large
            ));
        }
        if !p.blind.is_empty() {
            const SHOWN: usize = 3;
            let more = p.blind.len().saturating_sub(SHOWN);
            text.push_str(&format!(
                ". The rules hide everything in {} case(s), so nothing there is really compared: {}{}",
                p.blind.len(),
                p.blind[..p.blind.len().min(SHOWN)].join(", "),
                if more > 0 {
                    format!(" and {more} more")
                } else {
                    String::new()
                }
            ));
        }
        Some(text)
    }

    /// How much of the tolerance is in use, when something needed it.
    pub fn deviation_text(&self) -> Option<String> {
        let d = self.largest_deviation.as_ref()?;
        Some(format!(
            "largest difference accepted by float_tolerance: {:.1e}, `{}` and `{}` ({}, {} line {})",
            d.deviation, d.old, d.new, d.case, d.stream, d.line
        ))
    }

    /// The rules hide all of an output that the contract compares, in every case that has it.
    pub fn all_blind(&self) -> bool {
        self.planted
            .iter()
            .flat_map(|p| &p.streams)
            .any(|s| s.cases > 0 && s.hidden == s.cases)
    }
}

/// Collects the evidence of each matching case.
pub(crate) struct Collector<'a> {
    opts: &'a DiffOptions,
    /// The options without one of the rules, in the order of `report.rules`.
    without: Vec<DiffOptions>,
    report: Comparison,
}

impl<'a> Collector<'a> {
    pub(crate) fn new(opts: &'a DiffOptions) -> Self {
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
        let mut streams = vec!["stdout"];
        if opts.compare_stderr {
            streams.push("stderr");
        }
        // Trailing whitespace can't hide a letter or a digit: nothing to plant.
        let can_hide = !opts.replace.is_empty() || opts.float_tolerance.is_some();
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
        Collector {
            opts,
            without,
            report: Comparison {
                streams,
                rules,
                inexact: 0,
                overlapping: 0,
                planted,
                largest_deviation: None,
            },
        }
    }

    /// A case that matched. `streams` are the (old, new) pairs compared, stdout first.
    pub(crate) fn matched(&mut self, name: &str, streams: &[(&[u8], &[u8])], generated: bool) {
        if streams.iter().any(|(old, new)| old != new) {
            self.report.inexact += 1;
            self.measure(name, streams);
            let mut overlap = true;
            for (rule, opts) in self.report.rules.iter_mut().zip(&self.without) {
                if streams.iter().any(|(old, new)| !same(old, new, opts)) {
                    rule.needed_by += 1;
                    overlap = false;
                }
            }
            self.report.overlapping += usize::from(overlap);
        }
        if !generated {
            self.plant(name, streams);
        }
    }

    /// Change each output of a case, one character at a time, and compare again.
    fn plant(&mut self, name: &str, outputs: &[(&[u8], &[u8])]) {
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
            let spots = spots(old);
            if spots.is_empty() {
                continue;
            }
            let (mut noticed, mut letters_missed) = (0, false);
            for (at, len, with) in &spots {
                let mut changed = old.to_vec();
                changed.splice(*at..at + len, [*with]);
                if same(&changed, new, self.opts) {
                    letters_missed |= !with.is_ascii_digit();
                } else {
                    noticed += 1;
                }
            }
            // `^error.*` notices a change in `error`, and accepts any text after it. `took \d+ ms`
            // covers all of its line too, but only a number fits there.
            let hides_all = noticed == 0 || (letters_missed && fully_masked(old, self.opts));
            checked = true;
            stream.cases += 1;
            stream.hidden += usize::from(hides_all);
            planted.tried += spots.len();
            planted.noticed += noticed;
            stream.tried += spots.len();
            stream.noticed += noticed;
            if hides_all {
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

    /// Keep the largest difference between numbers that the tolerance accepted.
    fn measure(&mut self, name: &str, streams: &[(&[u8], &[u8])]) {
        if self.opts.float_tolerance.is_none() {
            return;
        }
        for (stream, (old, new)) in self.report.streams.iter().zip(streams) {
            let (old, new) = (prepare(old, self.opts), prepare(new, self.opts));
            let found = largest_deviation(name, stream, &old, &new);
            let so_far = self.report.largest_deviation.as_ref();
            if found.as_ref().map_or(0.0, |d| d.deviation) > so_far.map_or(0.0, |d| d.deviation) {
                self.report.largest_deviation = found;
            }
        }
    }

    pub(crate) fn finish(self) -> Comparison {
        self.report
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
        let mut c = Collector::new(opts);
        for (i, (old, new)) in cases.iter().enumerate() {
            assert!(same(old.as_bytes(), new.as_bytes(), opts), "{old} {new}");
            c.matched(
                &format!("case {i}"),
                &[(old.as_bytes(), new.as_bytes())],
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
            let mut c = Collector::new(&opts);
            for (i, (stdout, stderr)) in cases.iter().enumerate() {
                let stdout = stdout.as_bytes();
                let streams = [(stdout, stdout), (stderr.as_bytes(), &b"panicked"[..])];
                c.matched(&format!("case {i}"), &streams, false);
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
        let mut c = Collector::new(&took);
        c.matched("case", &[(b"took 5 ms", b"took 7 ms")], false);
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
        assert_eq!(spots("é9".as_bytes()), [(0, 2, b'x'), (2, 1, b'4')]);
        assert_eq!(spots(b"\xffx"), [(1, 1, b'y')]);
        let long = spots("abc ".repeat(1000).as_bytes());
        assert_eq!(long.len(), PLANTED);
        assert!(long.last().unwrap().0 > 3000);
    }
}
