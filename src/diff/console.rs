//! The report of `cargo riir diff` on the terminal.

use super::about::{args_text, findings_text, generator_text, omitted, other_ways, shown};
use super::never_ran;
use super::notes::SUGGESTED;
use super::report::{
    CANT_RUN, NOTHING_COMPARED, UNSTABLE, file_notes, files_text, fuzz_tally, partial_match,
    quiet_fuzz, quiet_lines, recorded_notes, skipped_seeds, warning,
};
use super::{DiffReport, Speed, current_difference, known, pin_hint, slower_text, unused_text};
use crate::ui::{bold, dim, green, orange, red, yellow};

/// The report on the terminal, with the first `show` failing cases.
pub fn print(r: &DiffReport, show: usize) {
    let generated = r.fuzz.as_ref().map_or(0, |f| f.generated);
    // What `broken_output` found is no input.
    let tried = |c: &&super::CaseResult| c.input.starts_with(super::BROKEN_OUTPUT);
    let corpus = r.total - generated - r.cases.iter().filter(tried).count();
    let mut header = match &r.partial {
        Some(p) => format!("— {} of {corpus} inputs", corpus - p.names.len()),
        None => format!("— {corpus} inputs"),
    };
    if r.fuzz.is_some() {
        header.push_str(&format!(" + {generated} generated"));
    }
    println!("{} {}", orange("🦀 cargo riir diff"), dim(&header));
    println!();
    let mut tally = format!("  {} {} match", green("✓"), r.matched);
    if r.accepted > 0 {
        tally.push_str(&format!("   {} {} accepted", yellow("≈"), r.accepted));
    }
    if r.known_failures.is_some() {
        tally.push_str(&format!("   {} {} known to fail", yellow("…"), r.known));
    }
    let new = if r.known_failures.is_some() {
        "new failures"
    } else {
        "differ"
    };
    println!("{tally}   {} {} {new}{}", red("✗"), r.failed, r.ways());
    if let Some(text) = r.limited_text() {
        println!("  {} {text}", yellow("!"));
    }
    if let Some(p) = &r.partial {
        println!(
            "  {} {} not run: {}",
            yellow("!"),
            p.not_run,
            p.by.join(", ")
        );
    }
    if let Some(old) = &r.old_recorded {
        println!("  {} old: {}", yellow("≈"), old.line());
    }
    // What the contract fixes needs no line: it is the same on every machine.
    if r.conditions.from_machine() {
        println!("  {} {}", yellow("≈"), r.conditions.locale_line());
    }
    if let Some(line) = r.conditions.replaced_line() {
        println!("  {} {line}", yellow("!"));
    }
    for line in quiet_lines(r) {
        println!("  {} {line}", yellow("≈"));
    }
    for line in known::lines(r) {
        // The ways to fail hang from the line before them.
        match line.strip_prefix("  ") {
            Some(way) => println!("      {}", dim(way)),
            None => println!("  {} {line}", yellow("…")),
        }
    }
    for c in r.cases.iter().filter(|c| c.accepted.is_some()) {
        println!(
            "  {} {} {}",
            yellow("≈"),
            c.input,
            dim(&format!("— {}", c.accepted.as_deref().unwrap_or("")))
        );
        println!("     {}", dim(&current_difference(c)));
        if let Some(pin) = pin_hint(c) {
            println!("     {}", dim(&format!("to accept only this: {pin}")));
        }
    }
    for s in &r.stale_accepts {
        println!("  {} accept {s}", yellow("!"));
    }
    if let Some(unused) = unused_text(&r.unused_replace) {
        println!("  {} {unused}", yellow("!"));
    }
    for note in r.compare_texts() {
        println!("  {} {note}", yellow("!"));
    }
    if r.comparison.rules.is_empty() {
        println!("  {}", dim(&format!("compared: {}", r.comparison.text())));
    } else {
        println!("  {} compared: {}", yellow("≈"), r.comparison.text());
        if let Some(planted) = r.comparison.planted_text() {
            println!("  {} {planted}", yellow("≈"));
        }
    }
    if let Some(files) = files_text(r) {
        println!("  {} files: {files}", dim("·"));
    }
    if let Some((line, nothing)) = r.broken_output.as_ref().and_then(|b| b.line()) {
        println!("  {} {line}", if nothing { yellow("!") } else { dim("·") });
    }
    if let Some(deviation) = r.comparison.deviation_text() {
        println!("  {} {deviation}", yellow("≈"));
    }
    if let Some(stderr) = r.stderr_text() {
        if r.stderr_ignored {
            println!("  {}", dim(&stderr));
        } else {
            println!("  {} {stderr}", yellow("!"));
        }
    }
    if let Some(text) = r.by_name_text() {
        let mut lines = text.lines();
        println!("  {} {}", yellow("!"), lines.next().unwrap_or_default());
        for line in lines {
            println!("      {}", dim(line));
        }
    }
    for c in r.failing().iter().take(show) {
        let shown = shown(r, c);
        println!();
        println!("  {} {}", red("✗"), bold(&c.input));
        for line in &shown.about {
            println!("     {}", dim(line));
        }
        for p in shown.problems {
            println!("     {p}");
        }
        if let Some(d) = shown.first_diff {
            println!("       {} {}", dim("old:"), d.old);
            println!("       {} {}", dim("new:"), d.new);
        }
    }
    if let Some(rest) = omitted(r, show) {
        println!("\n  {}", dim(&format!("…{rest} (use --show or --json)")));
        for way in other_ways(r, show) {
            println!("     {} · {}", way.count(), way.failure.how);
            println!(
                "       {}",
                dim(&format!("{} · {}", way.failure.id, way.example))
            );
        }
    }
    if let Some(entries) = r.suggested_toml() {
        println!("\n  {} {SUGGESTED}\n", yellow("?"));
        for line in entries.lines() {
            println!("     {line}");
        }
    }
    println!();
    if r.old_recorded.is_some() {
        println!(
            "  {}",
            dim(
                "⏱  no speed: nobody timed the original here, and times from another machine prove nothing"
            )
        );
    }
    if let (Some(s), Some(speed)) = (r.speedup, r.speed) {
        let verdict = match speed {
            Speed::Faster => green(&format!("🚀 {s:.1}x faster")),
            Speed::Slower => yellow(&format!(
                "🐢 {:.1}x slower — blazingly not fast yet (release build?)",
                1.0 / s
            )),
            Speed::Inconclusive => yellow(if r.runs < 2 {
                "inconclusive: one run per input is not a measurement (--runs 3)"
            } else {
                "inconclusive: the difference is within the noise"
            }),
        };
        println!(
            "  ⏱  old {:.2}s · new {:.2}s → {verdict}",
            r.old_total_ms / 1000.0,
            r.new_total_ms / 1000.0
        );
        println!(
            "  {}",
            dim(&format!(
                "(median of {} run(s), wall time incl. process start-up; use hyperfine/criterion for real benchmarks)",
                r.runs
            ))
        );
        if let Some(slower) = slower_text(&r.slower_cases) {
            println!("  {} {slower}", yellow("!"));
        }
    }
    if let Some(note) = &r.speed_note {
        println!("  {}", dim(&format!("⏱  {note}")));
    }
    if let Some(parallel) = &r.parallel {
        for note in parallel.lines() {
            println!("  {}", dim(&note));
        }
    }
    if let Some(f) = &r.fuzz {
        println!();
        let tally = format!(
            "🎲 {} generated from {} corpus case(s), seed {}: {}",
            f.generated,
            f.seeds,
            f.seed,
            fuzz_tally(f)
        );
        println!(
            "  {}",
            if f.failed > 0 {
                red(&tally)
            } else if f.not_run > 0 {
                yellow(&tally)
            } else {
                green(&tally)
            }
        );
        for line in quiet_fuzz(f)
            .into_iter()
            .chain(skipped_seeds(f))
            .chain(args_text(f))
            .chain(generator_text(f))
        {
            println!("  {}", dim(&line));
        }
        if let Some(text) = findings_text(f) {
            println!("  {}", dim(&text));
        }
        println!(
            "  {}",
            dim(&format!(
                "replay: {} · a pass covers these inputs, not every input",
                f.replay
            ))
        );
    }
    if corpus < 30 && r.partial.is_none() {
        println!();
        let hint = if r.fuzz.is_some() {
            "add edge cases and real-world samples."
        } else if r.old_recorded.is_some() {
            "add edge cases, real-world samples and, where the original runs, generated inputs (--run-old --fuzz 200)."
        } else {
            "add edge cases, real-world samples, and generated inputs (--fuzz 200)."
        };
        println!(
            "  {} Only {corpus} input{}. Parity over a handful of cases proves very little: {hint}",
            yellow("!"),
            if corpus == 1 { "" } else { "s" },
        );
    }
    println!();
    for line in r.coverage.lines() {
        println!("  {}", dim(&line));
    }
    for hint in &r.coverage.hints {
        println!("  {} {hint}", yellow("→"));
    }
    if !r.coverage.lines().is_empty() {
        println!();
    }
    let warning = warning(r);
    for note in file_notes(r, warning.as_ref())
        .iter()
        .chain(recorded_notes(r))
    {
        println!("  {} {note}\n", yellow("!"));
    }
    if let Some(text) = never_ran::text(&r.never_ran) {
        // Nothing about the port or the list follows from a run like this.
        println!("  {}", red(&text));
    } else if let Some(verdict) = known::verdict(r) {
        // With a list, never the words for parity, nor the ones for a port nobody gated yet.
        for why in warning.iter().filter(|_| r.failed == 0) {
            println!("  {}", yellow(why));
        }
        if r.nothing_compared {
            println!("  {}", red(NOTHING_COMPARED));
        } else if r.has_unstable() {
            println!("  {}", red(UNSTABLE));
        }
        let color = if r.failed > 0 { red } else { yellow };
        println!("  {}", color(&verdict));
    } else if let (0, Some(p)) = (r.failed, &r.partial) {
        if r.nothing_compared {
            println!("  {}", yellow(NOTHING_COMPARED));
        } else if let Some(warning) = warning {
            println!("  {}", yellow(&warning));
        }
        println!("  {}", yellow(&partial_match(p)));
    } else if let Some(warning) = warning {
        println!("  {}", yellow(&warning));
    } else if r.failed == 0 && r.accepted > 0 {
        println!(
            "  {}",
            green(&format!(
                "Parity holds{}, with {} accepted difference(s) on record. Ship the PR, keep the contract. 🦀",
                r.aside(),
                r.accepted
            ))
        );
    } else if r.failed == 0 {
        println!(
            "  {}",
            green(&format!(
                "Parity holds on every input{}. Ship the PR, keep the corpus. 🦀",
                r.aside()
            ))
        );
    } else if r.nothing_compared {
        println!("  {}", red(NOTHING_COMPARED));
    } else if r.has_unstable() {
        println!("  {}", red(UNSTABLE));
    } else if r.only_setup_failures() {
        println!("  {}", red(CANT_RUN));
    } else if r.speed == Some(Speed::Faster) {
        println!(
            "  {}",
            red("Blazingly fast and blazingly wrong. Fix the diffs before you post the benchmark.")
        );
    } else {
        println!(
            "  {}",
            red("Not a port yet: fix the diffs (or mark intended quirks with // PARITY:).")
        );
    }
}
