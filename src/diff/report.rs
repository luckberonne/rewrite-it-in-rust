//! Reports for people and CI: Markdown and JUnit. The terminal one is in `console`.

use super::quiet::reason;
use super::{CaseResult, DiffReport, FuzzSummary, Speed};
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
If they write files, make the commands print them (`rm -f out.json; tool {} out.json && cat out.json`).";

/// What a pass means when few matches have an output behind them.
pub const MOSTLY_EXIT_CODES: &str = "Nothing differs, but most matches compare only the exit code. Check that \
those cases are meant to print nothing, add inputs that succeed, or use --compare-stderr if the error text is the contract.";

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

/// How many matches have only an exit code behind them, for the reports.
pub fn quiet_lines(r: &DiffReport) -> Vec<String> {
    r.exit_code_only
        .text(r.matched)
        .into_iter()
        .chain(r.exit_code_only.example_text())
        .collect()
}

/// The same for generated inputs.
pub fn quiet_fuzz(f: &FuzzSummary) -> Option<String> {
    (f.only_exit_code > 0).then(|| {
        format!(
            "{} of {} matches: {}",
            f.only_exit_code,
            f.matched,
            reason(f.only_exit_code, f.both_reject, "reject the input")
        )
    })
}

/// A summary to paste into a pull request.
pub fn markdown(r: &DiffReport, show: usize) -> String {
    let mut md = String::new();
    let icon = match r.failed {
        0 if r.only_exit_codes || r.mostly_exit_codes() || r.comparison.all_blind() => "⚠️",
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
    for line in quiet_lines(r) {
        let _ = writeln!(md, "- {line}");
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
        for line in quiet_fuzz(f).into_iter().chain(skipped_seeds(f)) {
            let _ = writeln!(md, "- fuzz: {line}");
        }
    }
    if r.nothing_compared && r.failed > 0 {
        let _ = writeln!(md, "\n**{NOTHING_COMPARED}**");
    }
    if r.only_exit_codes {
        let _ = writeln!(md, "\n**{ONLY_EXIT_CODES}**");
    }
    if r.failed == 0 && r.mostly_exit_codes() && !r.only_exit_codes {
        let _ = writeln!(md, "\n**{MOSTLY_EXIT_CODES}**");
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
    let failing: Vec<_> = r
        .cases
        .iter()
        .filter(|c| !c.ok && c.accepted.is_none())
        .collect();
    if !failing.is_empty() {
        let _ = writeln!(md, "\n**Differences**\n");
        for c in failing.iter().take(show) {
            let _ = writeln!(md, "- `{}`: {}", c.input, c.problems.join("; "));
            if let Some(z) = &c.fuzz {
                let _ = writeln!(
                    md,
                    "  from `{}`: {}{}",
                    z.from,
                    z.mutations.join(", "),
                    z.saved
                        .as_deref()
                        .map(|p| format!(" → `{p}`"))
                        .unwrap_or_default()
                );
            }
            if let Some(d) = &c.first_diff {
                let _ = writeln!(md, "  ```\n  old: {}\n  new: {}\n  ```", d.old, d.new);
            }
        }
        if failing.len() > show {
            let _ = writeln!(md, "- …and {} more", failing.len() - show);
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
    if c.only_exit_code {
        md.push_str(">\n      <system-out>only the exit code was compared: neither program printed anything</system-out>\n    </testcase>\n");
        return;
    }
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
        let mut body = c.problems.join("\n");
        if let Some(z) = &c.fuzz {
            let _ = write!(body, "\nfrom {}: {}", z.from, z.mutations.join(", "));
            if let Some(saved) = &z.saved {
                let _ = write!(body, "\nsaved in {saved}");
            }
        }
        if let Some(d) = &c.first_diff {
            let _ = write!(
                body,
                "\n{} line {}\nold: {}\nnew: {}",
                d.stream, d.line, d.old, d.new
            );
        }
        let _ = writeln!(
            md,
            "      <failure type=\"parity\" message=\"{}\">{}</failure>",
            xml(&c.problems.join("; ")),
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
            .chain(quiet_lines(r))
            .chain(r.fuzz.as_ref().and_then(quiet_fuzz))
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
