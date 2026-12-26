//! The report, for people.

use super::Report;
use crate::ui::{bold, dim, green, thousands, yellow};

/// The report for a terminal, with `top` lines of each list.
pub fn text(r: &Report, top: usize) -> String {
    let mut out = format!(
        "{} — what no case runs of the original\n\n",
        bold("🦀 cargo riir coverage")
    );
    out.push_str(&format!("  {}\n", dim(&r.from)));
    if r.cases > 0 {
        let made = match r.generated {
            0 => String::new(),
            n => format!(" + {n} generated (seed {})", r.seed.unwrap_or_default()),
        };
        out.push_str(&format!("  {} case(s){made}\n", r.cases));
    }
    let share = format!("{:.0}%", r.percent().floor());
    out.push_str(&format!(
        "\n  {} of the lines run: {} of {}, in {} file(s)\n",
        bold(&share),
        thousands(r.lines_run),
        thousands(r.lines),
        r.files.len()
    ));
    if r.functions > 0 {
        out.push_str(&format!(
            "  functions called: {} of {}\n",
            thousands(r.functions_run),
            thousands(r.functions)
        ));
    }

    let away: Vec<&str> = r
        .files
        .iter()
        .filter(|f| !f.loaded)
        .map(|f| f.path.as_str())
        .collect();
    list(&mut out, "Files that no case loads", top, &away, |f| {
        (*f).to_string()
    });
    list(
        &mut out,
        "Functions that no case calls",
        top,
        &r.not_called,
        |f| {
            format!(
                "{}:{}  {}  {}",
                f.path,
                f.line,
                bold(&f.name),
                dim(&count(f.lines))
            )
        },
    );
    let title = "Lines that no case runs, in code that one does";
    list(&mut out, title, top, &r.not_run, |s| {
        let end = if s.last > s.first {
            format!("-{}", s.last)
        } else {
            String::new()
        };
        format!("{}:{}{end}  {}", s.path, s.first, dim(&s.text))
    });

    out.push('\n');
    for note in &r.notes {
        out.push_str(&format!("  {} {note}\n", yellow("!")));
    }
    if r.lines_run == r.lines && r.not_called.is_empty() && r.not_measured == 0 {
        out.push_str(&format!(
            "  {} every line of the original that was looked at runs in some case\n",
            green("✓")
        ));
    } else {
        out.push_str(
            "  → write a case for each of these, or know why there is none: a port that leaves them out passes.\n",
        );
    }
    out.push_str(&format!(
        "  {}\n",
        dim(
            "A line that runs is not one that is checked: a case may print nothing of what it did."
        )
    ));
    out
}

fn count(lines: usize) -> String {
    format!("{lines} line(s)")
}

fn list<T>(out: &mut String, title: &str, top: usize, all: &[T], one: impl Fn(&T) -> String) {
    if all.is_empty() {
        return;
    }
    out.push_str(&format!("\n  {title} ({}):\n", all.len()));
    for x in all.iter().take(top) {
        out.push_str(&format!("    {}\n", one(x)));
    }
    if all.len() > top {
        let more = format!("… {} more, see --top and --json", all.len() - top);
        out.push_str(&format!("    {}\n", dim(&more)));
    }
}
