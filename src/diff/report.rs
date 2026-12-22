//! Reports for people and CI: Markdown and JUnit. The terminal one is in `console`.

use super::{CaseResult, DiffReport, FirstDiff, FuzzSummary, Speed};
use crate::plan::code;
use crate::ui::thousands;
use std::fmt::Write as _;

/// How the speed claim reads in reports.
pub fn speed_text(speedup: Option<f64>, speed: Option<Speed>) -> Option<String> {
    let (s, speed) = (speedup?, speed?);
    Some(match speed {
        Speed::Faster => format!("{s:.1}x faster"),
        Speed::Slower => format!("{:.1}x slower", 1.0 / s),
        Speed::Inconclusive => "inconclusive".to_string(),
    })
}

/// What to do when both programs failed quietly on every case.
pub const NOTHING_COMPARED: &str = "Nothing was compared: both programs fail without output on every input. \
Check the commands and paths, add an input that succeeds, or use --compare-stderr if the error text is the contract.";

/// What a match without any output means.
pub const ONLY_EXIT_CODES: &str = "Only exit codes were compared: no matching case printed anything. \
If they write files, make the commands print them (`tool {} out.json && cat out.json`).";

/// What a pass means when the rules hide every output.
pub const ALL_BLIND: &str = "The outputs match because the contract hides them: no planted change was noticed \
in any case. Narrow the [[diff.replace]] patterns or the float_tolerance.";

/// What to do about programs that change their answer.
pub const UNSTABLE: &str = "A program gave different answers to the same input. Fix it, mask the part that \
changes with [[diff.replace]], or use --runs 1 if the command keeps state between runs.";

/// Why a corpus case is not a seed, for the reports.
pub fn skipped_seeds(f: &FuzzSummary) -> Option<String> {
    (f.accepted_skipped > 0).then(|| {
        format!(
            "{} accepted case(s) not mutated: their mutants would repeat the accepted difference",
            f.accepted_skipped
        )
    })
}

/// How many ways of failing the generated inputs showed, and what was kept of them.
pub fn findings_text(f: &FuzzSummary) -> Option<String> {
    let dir = f.findings.as_ref()?;
    let ways = match f.kinds {
        1 => "all in the same way".to_string(),
        n => format!("in {n} different ways"),
    };
    Some(format!(
        "{} fail, {ways}; examples in {dir}/: fix them, then move them into the corpus",
        f.failed
    ))
}

/// The failing generated input to look at: what was made of it, and how the programs differ on it.
pub(super) struct Shown<'a> {
    pub(super) about: Vec<String>,
    pub(super) problems: &'a [String],
    pub(super) first_diff: Option<&'a FirstDiff>,
}

/// A failing case as reports show it. A shrunk input takes the place of the generated one, since it
/// is the one that was saved and the one that can be read.
pub(super) fn shown(c: &CaseResult) -> Shown<'_> {
    let mut about = Vec::new();
    let shrunk = c.fuzz.as_ref().and_then(|z| z.shrunk.as_ref());
    if let Some(z) = &c.fuzz {
        about.push(format!("from {}: {}", z.from, z.mutations.join(", ")));
        if let Some(s) = shrunk {
            let more = match s.stopped {
                Some("time") => ", stopped by the clock",
                Some(_) => ", stopped by the limit of runs",
                None => "",
            };
            about.push(if s.to_bytes == s.from_bytes {
                format!("nothing smaller fails like this ({} runs{more})", s.runs)
            } else {
                format!(
                    "shrunk from {} to {} bytes ({} runs{more})",
                    thousands(s.from_bytes),
                    thousands(s.to_bytes),
                    s.runs
                )
            });
            about.extend(s.input.as_ref().map(|i| format!("input: {i}")));
        }
        about.extend(
            z.not_shrunk
                .as_ref()
                .map(|why| format!("not shrunk: {why}")),
        );
        about.extend(z.saved.as_ref().map(|path| format!("saved in {path}")));
        about.extend(z.same_as.as_ref().map(|name| format!("fails like {name}")));
    }
    Shown {
        about,
        problems: shrunk.map_or(&c.problems, |s| &s.problems),
        first_diff: shrunk.map_or(c.first_diff.as_ref(), |s| s.first_diff.as_ref()),
    }
}

/// What to say about the failing cases that are not listed.
pub(super) fn omitted(failing: &[&CaseResult], show: usize) -> Option<String> {
    let rest = failing.get(show..).filter(|rest| !rest.is_empty())?;
    Some(if rest.iter().all(|c| c.novelty() == 2) {
        format!("{} more generated inputs that fail like others", rest.len())
    } else {
        format!("{} more failing inputs", rest.len())
    })
}

/// A summary to paste into a pull request.
pub fn markdown(r: &DiffReport, show: usize) -> String {
    let mut md = String::new();
    let icon = match r.failed {
        0 if r.only_exit_codes || r.comparison.all_blind() => "⚠️",
        0 => "✅",
        _ => "❌",
    };
    let _ = writeln!(
        md,
        "### {icon} Parity: {}/{} match · {} accepted · {} differ\n",
        r.matched, r.total, r.accepted, r.failed
    );
    let _ = writeln!(md, "- old: `{}`\n- new: `{}`", r.old, r.new);
    let _ = writeln!(md, "- compared: {}", r.comparison.text());
    if let Some(planted) = r.comparison.planted_text() {
        let _ = writeln!(md, "- check of the contract: {planted}");
    }
    if let Some(speed) = speed_text(r.speedup, r.speed) {
        let _ = writeln!(
            md,
            "- speed: {speed} (old {:.2}s, new {:.2}s, median of {} run(s) incl. process start-up)",
            r.old_total_ms / 1000.0,
            r.new_total_ms / 1000.0,
            r.runs
        );
    }
    if let Some(f) = &r.fuzz {
        let _ = writeln!(
            md,
            "- fuzz: {} generated from {} corpus case(s), {} match, {} differ (replay: `--fuzz {} --seed {}`)",
            f.generated, f.seeds, f.matched, f.failed, f.requested, f.seed
        );
        if let Some(text) = findings_text(f) {
            let _ = writeln!(md, "- fuzz: {text}");
        }
        if let Some(skipped) = skipped_seeds(f) {
            let _ = writeln!(md, "- fuzz: {skipped}");
        }
    }
    if r.nothing_compared && r.failed > 0 {
        let _ = writeln!(md, "\n**{NOTHING_COMPARED}**");
    }
    if r.only_exit_codes {
        let _ = writeln!(md, "\n**{ONLY_EXIT_CODES}**");
    }
    if r.failed == 0 && r.comparison.all_blind() {
        let _ = writeln!(md, "\n**{ALL_BLIND}**");
    }
    if r.has_unstable() {
        let _ = writeln!(md, "\n**{UNSTABLE}**");
    }
    let accepted: Vec<_> = r.cases.iter().filter(|c| c.accepted.is_some()).collect();
    if !accepted.is_empty() {
        let _ = writeln!(md, "\n**Accepted differences**\n");
        for c in accepted {
            let _ = writeln!(
                md,
                "- `{}`: {}",
                c.input,
                c.accepted.as_deref().unwrap_or("")
            );
        }
    }
    if !r.stale_accepts.is_empty() {
        let _ = writeln!(md, "\n**Out-of-date accept entries**\n");
        for s in &r.stale_accepts {
            let _ = writeln!(md, "- {s}");
        }
    }
    let failing = r.failing();
    if !failing.is_empty() {
        let _ = writeln!(md, "\n**Differences**\n");
        for c in failing.iter().take(show) {
            let shown = shown(c);
            let _ = writeln!(md, "- `{}`: {}", c.input, shown.problems.join("; "));
            for line in &shown.about {
                let _ = writeln!(md, "  - {}", code(line));
            }
            if let Some(d) = shown.first_diff {
                let _ = writeln!(md, "  ```\n  old: {}\n  new: {}\n  ```", d.old, d.new);
            }
        }
        if let Some(rest) = omitted(&failing, show) {
            let _ = writeln!(md, "- …and {rest}");
        }
    }
    let _ = writeln!(md, "\n<sub>cargo riir diff</sub>");
    md
}

/// Text safe inside XML: escaped, and without the control characters XML 1.0 forbids.
pub(super) fn xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

pub(super) fn junit_case(md: &mut String, class: &str, c: &CaseResult) {
    let _ = write!(
        md,
        "    <testcase classname=\"{}\" name=\"{}\" time=\"{:.3}\"",
        xml(class),
        xml(&c.input),
        c.new_ms / 1000.0
    );
    if c.ok {
        md.push_str("/>\n");
        return;
    }
    md.push_str(">\n");
    if let Some(reason) = &c.accepted {
        let _ = writeln!(
            md,
            "      <skipped message=\"accepted in riir.toml: {}\"/>",
            xml(reason)
        );
    } else {
        let shown = shown(c);
        let mut body = shown.problems.join("\n");
        for line in &shown.about {
            let _ = write!(body, "\n{line}");
        }
        if let Some(d) = shown.first_diff {
            let _ = write!(
                body,
                "\n{} line {}\nold: {}\nnew: {}",
                d.stream, d.line, d.old, d.new
            );
        }
        let _ = writeln!(
            md,
            "      <failure type=\"parity\" message=\"{}\">{}</failure>",
            xml(&shown.problems.join("; ")),
            xml(&body)
        );
    }
    md.push_str("    </testcase>\n");
}

/// A JUnit XML report, for CI systems that show test results (GitHub, GitLab, Jenkins…).
/// Corpus and contract cases are one suite, generated cases another. Accepted differences are
/// skipped tests, with their reason; out-of-date accept entries are listed in `system-out`.
pub fn junit(r: &DiffReport) -> String {
    let generated = r.fuzz.as_ref().map_or(0, |f| f.generated);
    let (corpus, fuzzed) = r.cases.split_at(r.cases.len() - generated);
    let mut suites: Vec<(String, &str, &[CaseResult])> =
        vec![("parity".to_string(), "riir.parity", corpus)];
    if let Some(f) = &r.fuzz {
        suites.push((format!("fuzz (seed {})", f.seed), "riir.fuzz", fuzzed));
    }
    let count = |cases: &[CaseResult], pick: fn(&CaseResult) -> bool| {
        cases.iter().filter(|c| pick(c)).count()
    };
    let failed = |c: &CaseResult| !c.ok && c.accepted.is_none();
    let skipped = |c: &CaseResult| c.accepted.is_some();
    let seconds = |cases: &[CaseResult]| cases.iter().map(|c| c.new_ms).sum::<f64>() / 1000.0;

    let mut md = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        md,
        "<testsuites name=\"cargo riir diff\" tests=\"{}\" failures=\"{}\" errors=\"0\" skipped=\"{}\" time=\"{:.3}\">",
        r.cases.len(),
        count(&r.cases, failed),
        count(&r.cases, skipped),
        seconds(&r.cases)
    );
    for (name, class, cases) in suites {
        let _ = writeln!(
            md,
            "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{}\" errors=\"0\" skipped=\"{}\" time=\"{:.3}\">",
            xml(&name),
            cases.len(),
            count(cases, failed),
            count(cases, skipped),
            seconds(cases)
        );
        if class == "riir.parity" {
            let _ = writeln!(
                md,
                "    <properties>\n      <property name=\"old\" value=\"{}\"/>\n      <property name=\"new\" value=\"{}\"/>\n    </properties>",
                xml(&r.old),
                xml(&r.new)
            );
        }
        for c in cases {
            junit_case(&mut md, class, c);
        }
        let lines: Vec<String> = r
            .stale_accepts
            .iter()
            .map(|s| format!("out-of-date accept entry {s}"))
            .chain(r.only_exit_codes.then(|| ONLY_EXIT_CODES.to_string()))
            .chain(
                (!r.comparison.rules.is_empty())
                    .then(|| format!("compared: {}", r.comparison.text())),
            )
            .chain(r.comparison.planted_text())
            .collect();
        if class == "riir.parity" && !lines.is_empty() {
            let _ = writeln!(
                md,
                "    <system-out>{}</system-out>",
                xml(&lines.join("\n"))
            );
        }
        md.push_str("  </testsuite>\n");
    }
    md.push_str("</testsuites>\n");
    md
}
