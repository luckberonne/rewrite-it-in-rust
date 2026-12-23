//! Parts of the plan that say what to do next: cycles, units to split, where to resume.

use super::{PlanOptions, code, plan_command};
use crate::graph::{Cut, CycleAdvice};
use crate::scan::{ScanReport, Unit};
use crate::ui::thousands;
use std::fmt::Write as _;

/// A module of more lines than this is too big for one reviewable PR.
pub(super) const SPLIT_LINES: usize = 1000;

/// Modules listed in a line before "…and N more": cycles can have hundreds.
const SHOWN: usize = 6;

/// Why this unit comes where it does, plus the warning that it must be cut up first.
pub(super) fn why(u: &Unit) -> String {
    let mut parts = Vec::new();
    if u.code > SPLIT_LINES {
        parts.push(format!(
            "**split first**: {} lines, over {}",
            thousands(u.code),
            thousands(SPLIT_LINES)
        ));
    }
    parts.extend(u.reasons.iter().cloned());
    parts.join("; ")
}

fn modules(ids: &[String]) -> String {
    let head: Vec<String> = ids.iter().take(SHOWN).map(|id| code(id)).collect();
    match ids.len().saturating_sub(SHOWN) {
        0 => head.join(" ↔ "),
        more => format!("{} ↔ …{more} more", head.join(" ↔ ")),
    }
}

fn imports(n: usize) -> String {
    format!("{n} import{}", if n == 1 { "" } else { "s" })
}

fn cuts_line(cuts: &[Cut], complete: bool) -> String {
    let all: usize = cuts.iter().map(|c| c.references).sum();
    let list: Vec<String> = cuts
        .iter()
        .map(|c| {
            format!(
                "{} stops importing {} ({})",
                code(&c.from),
                code(&c.to),
                imports(c.references)
            )
        })
        .collect();
    let end = if complete {
        "No cycle is left after that."
    } else {
        "More cuts would follow: this is the design, not one bad import."
    };
    match cuts {
        [_] => format!("Cheapest cut: {}. {end}", list[0]),
        _ => format!(
            "Cheapest cuts, {} in all: {}. {end}",
            imports(all),
            list.join("; ")
        ),
    }
}

fn advice_line(a: &CycleAdvice) -> String {
    if a.port_whole {
        return format!(
            "Port it whole: {} modules and {} lines are small enough to move as one unit.",
            a.units,
            thousands(a.code)
        );
    }
    cuts_line(&a.cuts, a.complete)
}

/// The cycles, each with the cheapest way out. Imports are counted per module, from its own files.
pub(super) fn cycles(md: &mut String, r: &ScanReport) {
    if r.cycles.is_empty() {
        return;
    }
    let _ = writeln!(md, "### Dependency cycles to break first\n");
    for (i, c) in r.cycles.iter().take(10).enumerate() {
        let _ = writeln!(md, "- {}", modules(c));
        if let Some(a) = r.cycle_advice.get(i) {
            let _ = writeln!(md, "  - {}", advice_line(a));
        }
    }
    let _ = writeln!(
        md,
        "\nAn edge costs the imports that lead from one module to the other, counted in the \
files of the first. With no cut that ends the cycle by itself, the cheapest edges are removed one \
by one: a guess from the graph, to check by reading the code. A cut means pulling the shared part \
into its own module, or inverting the dependency behind an interface.\n"
    );
}

/// What a person needs to pick the work up after a break.
pub(super) fn resume(md: &mut String, r: &ScanReport, opts: &PlanOptions) {
    let _ = writeln!(md, "## Resume here\n");
    let first: Vec<String> = r.first_targets(3).iter().map(|u| code(&u.id)).collect();
    if first.is_empty() {
        let _ = writeln!(md, "- Next: pick the first self-contained module.");
    } else {
        let _ = writeln!(
            md,
            "- Next: the first row without a tick in the lowest wave below. When this plan was written, {}.",
            first.join(", ")
        );
    }
    let _ = writeln!(
        md,
        "- Before the next module: the original builds, its tests pass, and `cargo riir diff` is green on what is already ported (`cargo riir status` shows the runs kept with `--record`)."
    );
    let big: Vec<&Unit> = r.units.iter().filter(|u| u.code > SPLIT_LINES).collect();
    if !r.cycles.is_empty() {
        let _ = writeln!(
            md,
            "- {} dependency cycle(s) are listed below the waves: cut them before porting the modules in them.",
            r.cycles.len()
        );
    }
    if !big.is_empty() {
        let names: Vec<String> = big.iter().take(3).map(|u| code(&u.id)).collect();
        let _ = writeln!(
            md,
            "- {} module(s) have over {} lines and say \"split first\" in their row: {}{}.",
            big.len(),
            thousands(SPLIT_LINES),
            names.join(", "),
            if big.len() > 3 { ", …" } else { "" }
        );
    }
    let _ = writeln!(
        md,
        "- To refresh this plan after porting: `{} -o <this file>`. Ticked boxes and your notes stay.\n",
        plan_command(opts)
    );
}
