//! What reports say about a failing input: where it came from, and what was made of it.

use super::{CaseResult, FirstDiff, FuzzSummary};
use crate::ui::thousands;

/// How many ways of failing the generated inputs showed, and what was kept of them.
pub fn findings_text(f: &FuzzSummary) -> Option<String> {
    let dir = f.findings.as_ref()?;
    let ways = match f.kinds {
        1 => "all in the same way".to_string(),
        n => format!("in {n} different ways"),
    };
    Some(format!(
        "{} fail, {ways}; examples in {dir}/: fix them, then move them into the corpus",
        f.failed
    ))
}

/// The failing generated input to look at: what was made of it, and how the programs differ on it.
pub(super) struct Shown<'a> {
    pub(super) about: Vec<String>,
    pub(super) problems: &'a [String],
    pub(super) first_diff: Option<&'a FirstDiff>,
}

/// A failing case as reports show it. A shrunk input takes the place of the generated one, since it
/// is the one that was saved and the one that can be read.
pub(super) fn shown(c: &CaseResult) -> Shown<'_> {
    let mut about = Vec::new();
    let shrunk = c.fuzz.as_ref().and_then(|z| z.shrunk.as_ref());
    if let Some(z) = &c.fuzz {
        about.push(format!("from {}: {}", z.from, z.mutations.join(", ")));
        if let Some(s) = shrunk {
            let more = match s.stopped {
                Some("time") => ", stopped by the clock",
                Some(_) => ", stopped by the limit of runs",
                None => "",
            };
            about.push(if s.to_bytes == s.from_bytes {
                format!("nothing smaller fails like this ({} runs{more})", s.runs)
            } else {
                format!(
                    "shrunk from {} to {} bytes ({} runs{more})",
                    thousands(s.from_bytes),
                    thousands(s.to_bytes),
                    s.runs
                )
            });
            about.extend(s.input.as_ref().map(|i| format!("input: {i}")));
        }
        about.extend(
            z.not_shrunk
                .as_ref()
                .map(|why| format!("not shrunk: {why}")),
        );
        about.extend(z.saved.as_ref().map(|path| format!("saved in {path}")));
        about.extend(z.same_as.as_ref().map(|name| format!("fails like {name}")));
    }
    Shown {
        about,
        problems: shrunk.map_or(&c.problems, |s| &s.problems),
        first_diff: shrunk.map_or(c.first_diff.as_ref(), |s| s.first_diff.as_ref()),
    }
}

/// What to say about the failing cases that are not listed.
pub(super) fn omitted(failing: &[&CaseResult], show: usize) -> Option<String> {
    let rest = failing.get(show..).filter(|rest| !rest.is_empty())?;
    Some(if rest.iter().all(|c| c.novelty() == 2) {
        format!("{} more generated inputs that fail like others", rest.len())
    } else {
        format!("{} more failing inputs", rest.len())
    })
}
