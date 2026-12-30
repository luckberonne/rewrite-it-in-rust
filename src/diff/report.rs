//! Reports for people and CI: Markdown and JUnit. The terminal one is in `console`.

use super::about::{args_text, findings_text, generator_text, omitted, shown};
use super::known;
use super::never_ran;
use super::notes::SUGGESTED;
use super::quiet::reason;
use super::{
    CaseResult, DiffReport, FuzzSummary, Partial, Speed, current_difference, groups, pin_hint,
    slower_text, unused_text,
};
use crate::plan::code;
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

/// When the only cases that differ are the ones where a command could not run.
pub const CANT_RUN: &str = "Not compared: the differing cases are ones where a command can't run, so nothing shows \
the port wrong. Fix the commands, `before` or paths first; the times are not shown.";

/// What a match without any output means.
pub const ONLY_EXIT_CODES: &str = "Only exit codes were compared: no matching case printed anything, nor \
wrote anything in the files under comparison. If the programs write files, let them write to {out} \
(`tool {} {out}/report.json`) or list the files in [diff.files] compare.";

/// What a pass means when few matches have an output behind them.
pub const MOSTLY_EXIT_CODES: &str = "Nothing differs, but most matches compare only the exit code. Check that \
those cases are meant to print nothing, add inputs that succeed, or use --compare-stderr if the error text is the contract.";

/// What a pass means when the rules hide all of stdout or all of stderr.
pub const ALL_BLIND: &str = "The contract hides a whole output in every case, so a match says nothing about it. \
Narrow the [[diff.replace]] patterns or the float_tolerance.";

/// Why a run without differences is still not good news.
pub(super) fn warning(r: &DiffReport) -> Option<String> {
    if r.failed > 0 {
        None
    } else if let Some(verdict) = r.limited_verdict() {
        Some(verdict)
    } else if r.comparison.all_blind() {
        Some(ALL_BLIND.to_string())
    } else if r.only_exit_codes {
        Some(ONLY_EXIT_CODES.to_string())
    } else if r.mostly_exit_codes() && !r.nothing_compared {
        Some(match r.known {
            0 => MOSTLY_EXIT_CODES.to_string(),
            _ => MOSTLY_EXIT_CODES.replacen("Nothing differs", "Nothing new differs", 1),
        })
    } else {
        changed_inputs(r).or_else(|| uncompared(&r.uncompared_files, &r.new_beside_inputs))
    }
}

/// Everything to say about files that the comparison did not see, but for what is `said` already.
pub(super) fn file_notes(r: &DiffReport, said: Option<&String>) -> Vec<String> {
    [
        changed_inputs(r),
        uncompared(&r.uncompared_files, &r.new_beside_inputs),
    ]
    .into_iter()
    .flatten()
    .filter(|note| Some(note) != said)
    .collect()
}

/// What can differ only because the original ran somewhere else.
pub(super) fn recorded_notes(r: &DiffReport) -> &[String] {
    r.old_recorded.as_ref().map_or(&[], |old| &old.notes)
}

/// Up to five names, and how many more there are.
pub(super) fn some_of(files: &[String]) -> String {
    const SHOWN: usize = 5;
    let names: Vec<String> = files.iter().take(SHOWN).map(|f| format!("`{f}`")).collect();
    match files.len().saturating_sub(SHOWN) {
        0 => names.join(", "),
        more => format!("{} and {more} more", names.join(", ")),
    }
}

/// The inputs that the programs edited, and what to do about them.
fn changed_inputs(r: &DiffReport) -> Option<String> {
    (!r.changed_inputs.is_empty()).then(|| {
        format!(
            "A program changed files that other runs read: {}. What a run reads depends on the one \
             before it, so a match there proves nothing. Restore them, and let the commands work on a \
             copy in {{out}}.",
            some_of(&r.changed_inputs)
        )
    })
}

/// The files that nobody compared, and what to do about them.
pub(super) fn uncompared(files: &[String], beside_inputs: &[String]) -> Option<String> {
    let first = files.first()?;
    let mut note = format!(
        "Not compared: {} changed while the programs ran, and a run can see what the one before it \
         left. If they write it, delete it and add \
         `files = {{ compare = [\"{first}\"] }}` under [diff] in riir.toml, or let them write to \
         {{out}}. If it doesn't matter, say so with `ignore`.",
        some_of(files)
    );
    if !beside_inputs.is_empty() {
        let (subject, is, it) = match beside_inputs.len() {
            1 => ("It", "is", "it"),
            _ => ("They", "are", "them"),
        };
        // Don't repeat the names when they are the ones just given.
        let which = if beside_inputs == files {
            subject.to_string()
        } else {
            some_of(beside_inputs)
        };
        let _ = write!(
            note,
            " {which} {is} new in a folder of inputs: a run over that folder reads {it} as input, \
             even if ignored. Delete {it} before the next run."
        );
    }
    Some(note)
}

/// How many files were compared.
pub(super) fn files_text(r: &DiffReport) -> Option<String> {
    let f = r.files.as_ref()?;
    let ignored = if f.ignored > 0 {
        format!(", {} ignored", f.ignored)
    } else {
        String::new()
    };
    let edited = if f.edited_inputs > 0 {
        format!(
            "; in {} the programs edit the input, which is put back after each run",
            f.edited_inputs
        )
    } else {
        String::new()
    };
    Some(format!(
        "{} compared, in {} of {} cases{ignored}{edited}",
        f.compared,
        f.cases,
        r.cases.len()
    ))
}

/// What to do about programs that change their answer.
pub const UNSTABLE: &str = "A program gave different answers to the same input. Fix it, mask the part that \
changes with [[diff.replace]], or use --runs 1 if the command keeps state between runs.";

/// What a run without differences means when it left cases out.
pub fn partial_match(p: &Partial) -> String {
    format!(
        "No difference in the cases that ran, but only {}. Run them all before you call it parity.",
        p.text()
    )
}

/// `198 match, 2 differ`, and how many did not run.
pub fn fuzz_tally(f: &FuzzSummary) -> String {
    let mut tally = format!("{} match, {} differ", f.matched, f.failed);
    if f.known > 0 {
        let _ = write!(tally, ", {} known to fail", f.known);
    }
    if f.limited > 0 {
        let _ = write!(
            tally,
            ", {} not compared (same limit on both sides)",
            f.limited
        );
    }
    if f.not_run > 0 {
        let _ = write!(tally, ", {} not run", f.not_run);
    }
    tally
}

/// Why a corpus case is not a seed, for the reports.
pub fn skipped_seeds(f: &FuzzSummary) -> Option<String> {
    let mut parts = Vec::new();
    if f.accepted_skipped > 0 {
        parts.push(format!(
            "{} accepted case(s) not mutated: their mutants would repeat the accepted difference",
            f.accepted_skipped
        ));
    }
    if f.steps_skipped > 0 {
        parts.push(format!(
            "{} case(s) with steps not fuzzed: --fuzz changes inputs, and these have none",
            f.steps_skipped
        ));
    }
    (!parts.is_empty()).then(|| parts.join("; "))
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
    let warning = warning(r);
    let known_verdict = known::verdict(r);
    let icon = match r.failed {
        0 if r.partial.is_some() || warning.is_some() || known_verdict.is_some() => "⚠️",
        0 => "✅",
        _ => "❌",
    };
    let _ = writeln!(
        md,
        "### {icon} {}: {}/{} match · {} accepted · {}{} {}{}\n",
        if r.partial.is_some() {
            "Partial run"
        } else if known_verdict.is_some() || r.limited > 0 {
            "Not parity yet"
        } else {
            "Parity"
        },
        r.matched,
        r.total,
        r.accepted,
        if r.known_failures.is_some() {
            format!("{} known to fail · ", r.known)
        } else {
            String::new()
        },
        r.failed,
        if r.known_failures.is_some() {
            "new failures"
        } else {
            "differ"
        },
        r.partial
            .as_ref()
            .map(|p| format!(" · {} not run", p.not_run))
            .unwrap_or_default()
    );
    let recorded = r
        .old_recorded
        .as_ref()
        .map_or_else(String::new, |old| format!(", {}", old.line()));
    let _ = writeln!(md, "- old: `{}`{recorded}\n- new: `{}`", r.old, r.new);
    if let Some(p) = &r.partial {
        let _ = writeln!(md, "- partial: {}", p.text());
    }
    if let Some(text) = r.limited_text() {
        let _ = writeln!(md, "- {text}");
    }
    let _ = writeln!(md, "- {}", r.conditions.locale_line());
    if let Some(line) = r.conditions.replaced_line() {
        let _ = writeln!(md, "- {line}");
    }
    let known_lines = known::lines(r);
    for line in &known_lines {
        // The ways to fail hang from the line before them.
        match line.strip_prefix("  ") {
            Some(way) => writeln!(md, "  - {}", code(way)),
            None => writeln!(md, "- {line}"),
        }
        .unwrap_or_default();
    }
    let _ = writeln!(md, "- compared: {}", r.comparison.text());
    if let Some(planted) = r.comparison.planted_text() {
        let _ = writeln!(md, "- check of the contract: {planted}");
    }
    if let Some(unused) = unused_text(&r.unused_replace) {
        let _ = writeln!(md, "- {unused}");
    }
    for note in r.compare_texts() {
        let _ = writeln!(md, "- {note}");
    }
    if let Some(deviation) = r.comparison.deviation_text() {
        let _ = writeln!(md, "- {deviation}");
    }
    if let Some(stderr) = r.stderr_text() {
        let _ = writeln!(md, "- {stderr}");
    }
    if let Some(text) = r.by_name_text() {
        let (sentence, entry) = text.split_once('\n').unwrap_or((&text, ""));
        let _ = writeln!(md, "- {sentence}\n\n```toml\n{entry}\n```\n");
    }
    for line in quiet_lines(r) {
        let _ = writeln!(md, "- {line}");
    }
    if let Some(files) = files_text(r) {
        let _ = writeln!(md, "- files: {files}");
    }
    if let Some((line, _)) = r.broken_output.as_ref().and_then(|b| b.line()) {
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
    if let Some(note) = &r.speed_note {
        let _ = writeln!(md, "- {note}");
    }
    if let Some(slower) = slower_text(&r.slower_cases) {
        let _ = writeln!(md, "- {slower}");
    }
    if let Some(parallel) = &r.parallel {
        for note in parallel.lines() {
            let _ = writeln!(md, "- {note}");
        }
    }
    if let Some(f) = &r.fuzz {
        let _ = writeln!(
            md,
            "- fuzz: {} generated from {} corpus case(s), {} (replay: `{}`)",
            f.generated,
            f.seeds,
            fuzz_tally(f),
            f.replay
        );
        for line in quiet_fuzz(f)
            .into_iter()
            .chain(skipped_seeds(f))
            .chain(args_text(f))
            .chain(generator_text(f))
            .chain(findings_text(f))
        {
            let _ = writeln!(md, "- fuzz: {line}");
        }
    }
    for line in r.coverage.lines() {
        let _ = writeln!(md, "- {line}");
    }
    for hint in &r.coverage.hints {
        let _ = writeln!(md, "- hint: {hint}");
    }
    let never_ran = never_ran::text(&r.never_ran);
    if let Some(text) = &never_ran {
        let _ = writeln!(md, "\n**{text}**");
    } else if r.only_setup_failures() && !r.nothing_compared {
        let _ = writeln!(md, "\n**{CANT_RUN}**");
    }
    if r.nothing_compared && !r.passed() && never_ran.is_none() {
        let _ = writeln!(md, "\n**{NOTHING_COMPARED}**");
    }
    if let Some(verdict) = known_verdict.as_ref().filter(|_| never_ran.is_none()) {
        let _ = writeln!(md, "\n**{verdict}**");
    }
    if let Some(warning) = &warning {
        let _ = writeln!(md, "\n**{warning}**");
    }
    for note in file_notes(r, warning.as_ref())
        .iter()
        .chain(recorded_notes(r))
    {
        let _ = writeln!(md, "\n{note}");
    }
    if r.has_unstable() {
        let _ = writeln!(md, "\n**{UNSTABLE}**");
    }
    if let Some(entries) = r.suggested_toml() {
        let _ = writeln!(md, "\n{SUGGESTED}\n\n```toml\n{entries}```");
    }
    let accepted: Vec<_> = r.cases.iter().filter(|c| c.accepted.is_some()).collect();
    if !accepted.is_empty() {
        let _ = writeln!(md, "\n**Accepted differences**\n");
        for c in accepted {
            let _ = writeln!(
                md,
                "- `{}`: {}\n  - {}",
                c.input,
                c.accepted.as_deref().unwrap_or(""),
                current_difference(c)
            );
            if let Some(pin) = pin_hint(c) {
                let _ = writeln!(md, "  - to accept only this: `{pin}`");
            }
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
        md.push_str(&groups::table(r));
        let _ = writeln!(md, "\n**Differences**\n");
        for c in failing.iter().take(show) {
            let shown = shown(r, c);
            let _ = writeln!(md, "- `{}`: {}", c.input, shown.problems.join("; "));
            for line in &shown.about {
                let _ = writeln!(md, "  - {}", code(line));
            }
            if let Some(d) = shown.first_diff {
                let _ = writeln!(md, "  ```\n  old: {}\n  new: {}\n  ```", d.old, d.new);
            }
        }
        if let Some(rest) = omitted(r, show) {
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

fn junit_case(md: &mut String, class: &str, r: &DiffReport, c: &CaseResult) {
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
            "      <skipped message=\"accepted in riir.toml: {}\">{}</skipped>",
            xml(reason),
            xml(&current_difference(c))
        );
    } else if c.limit.is_some() {
        let _ = writeln!(
            md,
            "      <skipped message=\"not compared: both programs hit the same limit\">{}</skipped>",
            xml(&c.problems.join("; "))
        );
    } else if let Some(reason) = known::junit_reason(r, c) {
        let _ = writeln!(
            md,
            "      <skipped message=\"{}\">{}</skipped>",
            xml(&reason),
            xml(&c.problems.join("; "))
        );
    } else {
        let shown = shown(r, c);
        let mut body = shown.problems.join("\n");
        for line in &shown.about {
            let _ = write!(body, "\n{line}");
        }
        if let Some(d) = shown.first_diff {
            let _ = write!(
                body,
                "\n{} {}\nold: {}\nnew: {}",
                d.stream,
                d.at(),
                d.old,
                d.new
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
/// Corpus and contract cases are one suite, generated cases another. Accepted differences and cases
/// left out of the run are skipped tests, with the reason; out-of-date accept entries are listed in
/// `system-out`.
pub fn junit(r: &DiffReport) -> String {
    let first_generated = r.cases.iter().position(|c| c.fuzz.is_some());
    let (corpus, fuzzed) = r.cases.split_at(first_generated.unwrap_or(r.cases.len()));
    let not_run = r.partial.as_ref().map_or(&[][..], |p| &p.names);
    let mut suites: Vec<(String, &str, &[CaseResult])> =
        vec![("parity".to_string(), "riir.parity", corpus)];
    if let Some(f) = &r.fuzz {
        suites.push((format!("fuzz (seed {})", f.seed), "riir.fuzz", fuzzed));
    }
    let count = |cases: &[CaseResult], pick: fn(&CaseResult) -> bool| {
        cases.iter().filter(|c| pick(c)).count()
    };
    let failed = CaseResult::fails;
    let skipped = |c: &CaseResult| c.accepted.is_some() || c.known.is_some() || c.limit.is_some();
    // Not `sum`: the sum of nothing is -0.0, and a suite can be empty.
    let seconds = |cases: &[CaseResult]| cases.iter().fold(0.0, |t, c| t + c.new_ms) / 1000.0;

    let mut md = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        md,
        "<testsuites name=\"cargo riir diff\" tests=\"{}\" failures=\"{}\" errors=\"0\" skipped=\"{}\" time=\"{:.3}\">",
        r.cases.len() + not_run.len(),
        count(&r.cases, failed),
        count(&r.cases, skipped) + not_run.len(),
        seconds(&r.cases)
    );
    for (name, class, cases) in suites {
        let not_run = if class == "riir.parity" { not_run } else { &[] };
        let _ = writeln!(
            md,
            "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{}\" errors=\"0\" skipped=\"{}\" time=\"{:.3}\">",
            xml(&name),
            cases.len() + not_run.len(),
            count(cases, failed),
            count(cases, skipped) + not_run.len(),
            seconds(cases)
        );
        if class == "riir.parity" {
            let _ = writeln!(
                md,
                "    <properties>\n      <property name=\"old\" value=\"{}\"/>\n{}      <property name=\"new\" value=\"{}\"/>\n    </properties>",
                xml(&r.old),
                r.old_recorded.as_ref().map_or_else(String::new, |old| {
                    format!(
                        "      <property name=\"old_recorded\" value=\"{}\"/>\n",
                        xml(&old.text())
                    )
                }),
                xml(&r.new)
            );
        }
        for c in cases {
            junit_case(&mut md, class, r, c);
        }
        for name in not_run {
            let _ = writeln!(
                md,
                "    <testcase classname=\"{class}\" name=\"{}\" time=\"0.000\">\n      <skipped message=\"not run\"/>\n    </testcase>",
                xml(name)
            );
        }
        let lines: Vec<String> = never_ran::text(&r.never_ran)
            .into_iter()
            .chain(
                r.partial
                    .iter()
                    .map(|p| format!("partial run: {}", p.text())),
            )
            .chain(groups::lines(r))
            .chain(known::lines(r))
            .chain(known::verdict(r))
            .chain(
                r.stale_accepts
                    .iter()
                    .map(|s| format!("out-of-date accept entry {s}")),
            )
            .chain(r.only_exit_codes.then(|| ONLY_EXIT_CODES.to_string()))
            .chain(r.conditions.replaced_line())
            .chain(
                r.old_recorded
                    .iter()
                    .map(|old| format!("old: {}", old.line())),
            )
            .chain(files_text(r).map(|files| format!("files: {files}")))
            .chain(file_notes(r, None))
            .chain(recorded_notes(r).iter().cloned())
            .chain(quiet_lines(r))
            .chain(r.fuzz.as_ref().and_then(quiet_fuzz))
            .chain(
                (!r.comparison.rules.is_empty())
                    .then(|| format!("compared: {}", r.comparison.text())),
            )
            .chain(r.comparison.planted_text())
            .chain(slower_text(&r.slower_cases))
            .chain(unused_text(&r.unused_replace))
            .chain(r.compare_texts())
            .chain(r.comparison.deviation_text())
            .chain(r.stderr_text())
            .chain(r.by_name_text())
            .chain(
                r.suggested_toml()
                    .map(|toml| format!("{SUGGESTED}\n\n{toml}")),
            )
            .chain((r.failed == 0 && r.comparison.all_blind()).then(|| ALL_BLIND.to_string()))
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
