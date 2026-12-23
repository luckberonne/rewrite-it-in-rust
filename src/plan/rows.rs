//! Reading a plan back: which modules it lists, in what order, and which the user ticked.
//!
//! `next` follows the file a person has edited, so a module they moved up goes first and one they
//! ticked by hand counts as done.

use super::merge::cells;

/// A row of a wave table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Row {
    pub id: String,
    pub ticked: bool,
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
    let padded = body.starts_with(' ') && body.ends_with(' ') && body.trim().starts_with('`')
        || body.starts_with(' ') && body.ends_with(' ') && body.trim().ends_with('`');
    let body = if padded {
        &body[1..body.len() - 1]
    } else {
        body
    };
    Some(body.to_string())
}

/// Rows of the module tables (`| [ ] | `id` | …`), in file order. Anything else is skipped.
pub fn rows(plan: &str) -> Vec<Row> {
    plan.lines()
        .filter_map(|line| {
            let c = cells(line)?;
            let mark = c.first()?.strip_prefix('[')?.strip_suffix(']')?;
            let ticked = !mark.trim().is_empty();
            Some(Row {
                id: unquote(c.get(1)?)?,
                ticked,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_order_ticks_and_escaped_names() {
        let plan = "### Wave 0\n\n| | Module | Files | Lines |\n|---|---|---|---:|\n\
| [x] | `a` | `a.py` | 3 |\n| [ ] | `b\\|c` | `b.py` | 4 |\n| [ ] | `` we`ird `` | x | 1 |\ntext | [ ] | no\n";
        let r = rows(plan);
        let ids: Vec<_> = r.iter().map(|r| r.id.as_str()).collect();
        assert_eq!(ids, ["a", "b|c", "we`ird"]);
        assert!(r[0].ticked && !r[1].ticked);
    }
}
