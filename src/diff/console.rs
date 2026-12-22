//! The report of `cargo riir diff` on the terminal.

use super::notes::SUGGESTED;
use super::report::{ALL_BLIND, NOTHING_COMPARED, ONLY_EXIT_CODES, UNSTABLE, skipped_seeds};
use super::{DiffReport, Speed};
use crate::ui::{bold, dim, green, orange, red, yellow};

/// The report on the terminal, with the first `show` failing cases.
pub fn print(r: &DiffReport, show: usize) {
    let header = match &r.fuzz {
        Some(f) => format!(
            "— {} inputs + {} generated",
            r.total - f.generated,
            f.generated
        ),
        None => format!("— {} inputs", r.total),
    };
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
    for c in r.cases.iter().filter(|c| c.accepted.is_some()) {
        println!(
            "  {} {} {}",
            yellow("≈"),
            c.input,
            dim(&format!("— {}", c.accepted.as_deref().unwrap_or("")))
        );
    }
    for s in &r.stale_accepts {
        println!("  {} accept {s}", yellow("!"));
    }
    if r.comparison.rules.is_empty() {
        println!("  {}", dim(&format!("compared: {}", r.comparison.text())));
    } else {
        println!("  {} compared: {}", yellow("≈"), r.comparison.text());
        if let Some(planted) = r.comparison.planted_text() {
            println!("  {} {planted}", yellow("≈"));
        }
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
    }
    if let Some(f) = &r.fuzz {
        println!();
        let tally = format!(
            "🎲 {} generated from {} corpus case(s), seed {}: {} match, {} differ",
            f.generated, f.seeds, f.seed, f.matched, f.failed
        );
        println!(
            "  {}",
            if f.failed == 0 {
                green(&tally)
            } else {
                red(&tally)
            }
        );
        if let Some(skipped) = skipped_seeds(f) {
            println!("  {}", dim(&skipped));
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
                "replay: --fuzz {} --seed {} · a pass covers these inputs, not every input",
                f.requested, f.seed
            ))
        );
    }
    let corpus = r.total - r.fuzz.as_ref().map_or(0, |f| f.generated);
    if corpus < 30 {
        println!();
        let hint = if r.fuzz.is_some() {
            "add edge cases and real-world samples."
        } else {
            "add edge cases, real-world samples, and generated inputs (--fuzz 200)."
        };
        println!(
            "  {} Only {corpus} inputs. Parity over a handful of cases proves very little: {hint}",
            yellow("!"),
        );
    }
    println!();
    if r.failed == 0 && r.comparison.all_blind() {
        println!("  {}", yellow(ALL_BLIND));
    } else if r.only_exit_codes {
        println!("  {}", yellow(ONLY_EXIT_CODES));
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
