//! The report of `cargo riir diff` on the terminal.

use super::notes::SUGGESTED;
use super::report::{
    NOTHING_COMPARED, UNSTABLE, file_notes, files_text, fuzz_tally, partial_match, quiet_fuzz,
    quiet_lines, recorded_notes, skipped_seeds, warning,
};
use super::{DiffReport, Speed, current_difference, pin_hint, slower_text, unused_text};
use crate::ui::{bold, dim, green, orange, red, yellow};

/// The report on the terminal, with the first `show` failing cases.
pub fn print(r: &DiffReport, show: usize) {
    let generated = r.fuzz.as_ref().map_or(0, |f| f.generated);
    let corpus = r.total - generated;
    let mut header = match &r.partial {
        Some(p) => format!("— {} of {corpus} inputs", corpus - p.names.len()),
        None => format!("— {corpus} inputs"),
    };
    if r.fuzz.is_some() {
        header.push_str(&format!(" + {generated} generated"));
    }
    println!("{} {}", orange("🦀 cargo riir diff"), dim(&header));
    println!();
    if r.accepted > 0 {
        println!(
            "  {} {} match   {} {} accepted   {} {} differ",
            green("✓"),
            r.matched,
            yellow("≈"),
            r.accepted,
            red("✗"),
            r.failed
        );
    } else {
        println!(
            "  {} {} match   {} {} differ",
            green("✓"),
            r.matched,
            red("✗"),
            r.failed
        );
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
        let text = format!("old: {} ({}); it did not run now", old.text(), old.file);
        println!("  {} {text}", yellow("≈"));
    }
    for line in quiet_lines(r) {
        println!("  {} {line}", yellow("≈"));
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
    for c in r
        .cases
        .iter()
        .filter(|c| !c.ok && c.accepted.is_none())
        .take(show)
    {
        println!();
        println!("  {} {}", red("✗"), bold(&c.input));
        if let Some(z) = &c.fuzz {
            let saved = z
                .saved
                .as_deref()
                .map(|p| format!(" → {p}"))
                .unwrap_or_default();
            println!(
                "     {}",
                dim(&format!(
                    "from {}: {}{saved}",
                    z.from,
                    z.mutations.join(", ")
                ))
            );
        }
        for p in &c.problems {
            println!("     {p}");
        }
        if let Some(d) = &c.first_diff {
            println!("       {} {}", dim("old:"), d.old);
            println!("       {} {}", dim("new:"), d.new);
        }
    }
    if r.failed > show {
        println!(
            "\n  {}",
            dim(&format!(
                "…{} more failing inputs (use --show or --json)",
                r.failed - show
            ))
        );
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
        for line in quiet_fuzz(f).into_iter().chain(skipped_seeds(f)) {
            println!("  {}", dim(&line));
        }
        if let Some(dir) = &f.findings {
            println!(
                "  {}",
                dim(&format!(
                    "failing inputs saved in {dir}/: fix them, then move them into the corpus"
                ))
            );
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
            "  {} Only {corpus} inputs. Parity over a handful of cases proves very little: {hint}",
            yellow("!"),
        );
    }
    println!();
    let warning = warning(r);
    for note in file_notes(r, warning.as_ref())
        .iter()
        .chain(recorded_notes(r))
    {
        println!("  {} {note}\n", yellow("!"));
    }
    if let (0, Some(p)) = (r.failed, &r.partial) {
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
