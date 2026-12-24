//! Reading a plan back: which modules it lists, in what order, and which the user ticked.
//!
//! `next` follows the file a person has edited, so a module they moved up goes first and one they
//! ticked by hand counts as done.

use super::by_hand::SECTION;
use super::merge::{GONE, cells};

/// A row of a wave table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub ticked: bool,
    /// The paths of its Files cell, which a unit written by hand needs.
    pub files: Vec<String>,
    /// It is in the section for the units that a person writes. The others are the scan's, or were.
    pub by_hand: bool,
}

/// The module of a cell written by `cell`: the text of its code span, with `\|` undone.
fn unquote(cell: &str) -> Option<String> {
    let inner = cell.replace("\\|", "|");
    let fence = inner.chars().take_while(|&c| c == '`').count();
    if fence == 0 || inner.len() < 2 * fence {
        return None;
    }
    let body = &inner[fence..inner.len() - fence];
    // `code` pads with one space a span that starts or ends with a backtick.
    let edge = body.trim();
    let padded = body.starts_with(' ')
        && body.ends_with(' ')
        && (edge.starts_with('`') || edge.ends_with('`'));
    let body = if padded {
        &body[1..body.len() - 1]
    } else {
        body
    };
    Some(body.to_string())
}

/// A name as the tool writes it, in a code span, or as a person may: bare.
fn name(cell: &str) -> Option<String> {
    if cell.contains('`') {
        return unquote(cell);
    }
    let bare = cell.replace("\\|", "|").trim().to_string();
    (!bare.is_empty()).then_some(bare)
}

/// The paths of a cell: one to a line (`<br>`), or separated by commas.
fn files(cell: &str) -> Vec<String> {
    cell.split("<br>")
        .flat_map(|line| {
            // A comma inside a code span is part of the name.
            match name(line.trim()) {
                Some(one) if line.trim().starts_with('`') && !one.contains('`') => vec![one],
                _ => line.split(',').filter_map(|p| name(p.trim())).collect(),
            }
        })
        .collect()
}

/// A row of a module table: `| [ ] | `id` | `file`<br>`file` | …`.
fn row(cells: &[&str]) -> Option<Row> {
    let mark = cells.first()?.strip_prefix('[')?.strip_suffix(']')?;
    Some(Row {
        id: name(cells.get(1)?)?,
        ticked: !mark.trim().is_empty(),
        files: cells.get(2).map(|c| files(c)).unwrap_or_default(),
        by_hand: false,
    })
}

/// The heading a line is under.
#[derive(Default)]
pub(super) struct Section {
    gone: bool,
    by_hand: bool,
}

impl Section {
    /// Read the next line.
    pub(super) fn see(&mut self, line: &str) {
        let line = line.trim_end();
        if line.starts_with("## ") {
            self.gone = line == GONE;
        }
        if line.starts_with('#') {
            self.by_hand = line.starts_with(SECTION);
        }
    }

    /// The unit of a row in it.
    pub(super) fn row(&self, cells: &[&str]) -> Option<Row> {
        let mut row = row(cells)?;
        row.by_hand = self.by_hand;
        Some(row)
    }
}

/// Rows of the module tables, in file order. Anything else is skipped, and so are the rows the plan
/// keeps of modules that are gone.
pub fn rows(plan: &str) -> Vec<Row> {
    let mut section = Section::default();
    plan.lines()
        .filter_map(|line| {
            section.see(line);
            section.row(&cells(line)?).filter(|_| !section.gone)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_order_ticks_and_escaped_names() {
        let plan = "### Wave 0\n\n| | Module | Files | Lines |\n|---|---|---|---:|\n\
| [x] | `a` | `a.py` | 3 |\n| [ ] | `b\\|c` | `b.py` | 4 |\n| [ ] | `` `we`ird `` | x | 1 |\ntext | [ ] | no\n";
        let r = rows(plan);
        let ids: Vec<_> = r.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["a", "b|c", "`we`ird"]);
        assert!(r[0].ticked && !r[1].ticked);
        assert_eq!(r[0].files, ["a.py"]);
    }

    #[test]
    fn a_row_written_by_hand_needs_no_code_spans() {
        let plan = "| [ ] | convert | bin/convert.pl, lib/Convert.pm |\n\
| [ ] | `io` | `a,b.pl`<br>`c.pl` | | | |\n| [ ] | `two` | `a.pl`, `b.pl` |\n| [ ] | | x |\n";
        let r = rows(plan);
        assert_eq!(r.len(), 3);
        assert_eq!(r[0].id, "convert");
        assert_eq!(r[0].files, ["bin/convert.pl", "lib/Convert.pm"]);
        assert_eq!(r[1].files, ["a,b.pl", "c.pl"]);
        assert_eq!(r[2].files, ["a.pl", "b.pl"]);
    }

    #[test]
    fn a_row_knows_whether_a_person_wrote_it() {
        let plan = "### Wave 0 — 1 module\n| [ ] | `a` | `a.py` |\n### Units written by hand\n\n| [ ] | `b` | `b.pl` |\n\
## No longer in this plan\n| [x] | `c` | `c.py` |\n## Notes\n| [ ] | `d` | `d.py` |\n";
        let found: Vec<_> = rows(plan).into_iter().map(|r| (r.id, r.by_hand)).collect();
        let is = |id: &str, by_hand| (id.to_string(), by_hand);
        assert_eq!(found, [is("a", false), is("b", true), is("d", false)]);
    }
}
