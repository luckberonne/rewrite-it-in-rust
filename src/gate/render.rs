//! The report for people. Short: an agent reads it at every attempt.

use super::{Check, Example, Report, Status};
use crate::ui::{bold, dim, green, orange, red, yellow};

fn mark(s: Status) -> String {
    match s {
        Status::Pass => green("pass       "),
        Status::Fail => red("FAIL       "),
        Status::NotChecked => yellow("NOT CHECKED"),
        Status::NotApplicable => dim("n/a        "),
    }
}

/// One line per check, then what to look at first.
pub fn text(r: &Report) -> String {
    let mut out = format!(
        "{}  {}\n\n",
        orange("🦀 cargo riir gate"),
        dim(&match &r.container {
            Some(image) => format!("against {}, in {image} without network", r.base),
            None => format!("against {}", r.base),
        })
    );
    for c in &r.checks {
        out.push_str(&line(c));
        out.push_str(&examples(c));
    }
    out.push('\n');
    if r.passed {
        out.push_str(&format!(
            "{}{}\n",
            green(&bold("PASS: every check passed")),
            empty(r)
        ));
    } else {
        out.push_str(&format!(
            "{} fingerprint {}\n",
            red(&bold("FAIL")),
            bold(&r.fingerprint)
        ));
        // Only a unit under `--unit` remembers the last run: without one, nothing repeated.
        if r.unit.as_ref().is_some_and(|n| n.repeats >= 2) {
            out.push_str(&dim(
                "The same fingerprint as the last run: the last change did not touch the problem.\n",
            ));
        }
        out.push_str(&format!("\n{}\n", bold("Look at first")));
        for l in &r.look_first {
            out.push_str(&format!("  - {}\n", clip(l)));
        }
    }
    if let Some(why) = &r.not_in_use {
        out.push_str(&format!(
            "{}\n",
            yellow(&bold(&format!("NOT IN USE: {why}")))
        ));
    }
    for c in &r.caveats {
        out.push_str(&format!("{}\n", yellow(&format!("note: {c}"))));
    }
    if let Some(seed) = r.seed {
        out.push_str(&dim(&format!("\nfuzz seed {seed}; replay: {}\n", r.replay)));
    }
    if let Some(n) = &r.unit {
        out.push_str(&format!(
            "\n{} {}, attempt {}: {}\n",
            bold(&n.unit),
            n.status,
            n.attempts,
            n.advice
        ));
    }
    if let Some(rec) = &r.recorded {
        out.push_str(&format!("{rec}\n"));
    }
    out
}

/// Said next to PASS: the checks that passed with nothing to hold the port with.
fn empty(r: &Report) -> String {
    let n = r
        .checks
        .iter()
        .filter(|c| c.protected == Some(false))
        .count();
    match n {
        0 => String::new(),
        1 => yellow("; 1 of them protected nothing"),
        _ => yellow(&format!("; {n} of them protected nothing")),
    }
}

/// What to read under a check. A failure shows its first examples; what a check lists to be read
/// is shown even when it passes, because a pass that hides a doubt is no use.
fn examples(c: &Check) -> String {
    const LISTED: usize = 8;
    let mut out = String::new();
    let shown: Vec<&String> = if c.status.blocks() && !c.details.is_empty() {
        c.details.iter().collect()
    } else {
        c.listed.iter().take(LISTED).collect()
    };
    for (i, d) in shown.iter().enumerate() {
        // One example that the reason already says is not said twice.
        if !c.reason.contains(d.as_str()) {
            out.push_str(&format!("{}\n", dim(&format!("{:29}{}", "", clip(d)))));
        }
        if c.status.blocks()
            && let Some(e) = c.examples.get(i)
        {
            out.push_str(&case(e));
        }
    }
    if !c.status.blocks() && c.listed.len() > LISTED {
        let more = format!("… {} more in --json", c.listed.len() - LISTED);
        out.push_str(&format!("{}\n", dim(&format!("{:29}{more}", ""))));
    }
    out
}

/// Under a way to fail: its shortest case, and what the two programs do with it.
fn case(e: &Example) -> String {
    const PROBLEMS: usize = 3;
    let mut lines = vec![match &e.saved {
        Some(path) => format!("{}, saved in {path}", e.case),
        None => e.case.clone(),
    }];
    lines.extend(e.args.as_ref().map(|a| format!("arguments: {a}")));
    lines.extend(e.input.as_ref().map(|i| format!("input: {i}")));
    lines.extend(e.problems.iter().take(PROBLEMS).cloned());
    if let Some(d) = &e.first_diff {
        let (old, new) = near(&d.old, &d.new);
        lines.push(format!("  old: {old}"));
        lines.push(format!("  new: {new}"));
    }
    lines
        .iter()
        .map(|l| format!("{}\n", dim(&format!("{:31}{}", "", clip(l)))))
        .collect()
}

/// Both sides of a line that differs, cut so that the difference stays in view: `clip` keeps the
/// start of a line, and a difference further on would be left out of it.
fn near(old: &str, new: &str) -> (String, String) {
    const WIDTH: usize = 120;
    const BEFORE: usize = 40;
    let same = old
        .chars()
        .zip(new.chars())
        .take_while(|(a, b)| a == b)
        .count();
    let from = if same < WIDTH - BEFORE {
        0
    } else {
        same - BEFORE
    };
    let cut = |text: &str| {
        let mut rest = text.chars().skip(from);
        let shown: String = rest.by_ref().take(WIDTH).collect();
        let start = if from > 0 { "…" } else { "" };
        let end = if rest.next().is_some() { "…" } else { "" };
        format!("{start}{shown}{end}")
    };
    (cut(old), cut(new))
}

fn line(c: &Check) -> String {
    format!("  {} {:<14} {}\n", mark(c.status), c.id, clip(&c.reason))
}

/// A line of a report is one line of a screen.
fn clip(text: &str) -> String {
    const MAX: usize = 150;
    let one: String = text.lines().next().unwrap_or("").to_string();
    if one.chars().count() <= MAX {
        return one;
    }
    let cut: String = one.chars().take(MAX - 1).collect();
    format!("{cut}…")
}
