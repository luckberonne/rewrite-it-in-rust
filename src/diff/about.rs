//! What reports say about a failing input: where it came from, and what was made of it.

use super::{CaseResult, DiffReport, FailureGroup, FirstDiff, FuzzSummary, Shrunk, known};
use crate::ui::thousands;

/// How many generated inputs fail, and where to look at them.
pub fn findings_text(f: &FuzzSummary) -> Option<String> {
    let dir = f.findings.as_ref()?;
    Some(format!(
        "{} fail; examples in {dir}/: fix them, then move them into the corpus",
        f.failed
    ))
}

/// Where the generated inputs come from, when a generator made some.
pub fn generator_text(f: &FuzzSummary) -> Option<String> {
    let g = f.generator.as_ref()?;
    let mut text = format!(
        "{} inputs from the generator, {} mutated from the corpus",
        g.inputs, g.mutated
    );
    if let Some(asked) = g.asked {
        text.push_str(&format!(
            "; the generator was asked for {asked} and repeats itself"
        ));
    }
    Some(text)
}

/// What `[diff.fuzz] args` did, for the reports.
pub fn args_text(f: &FuzzSummary) -> Option<String> {
    let a = f.args.as_ref()?;
    let mut text = format!(
        "arguments from {} listed option(s): {} of {} cases got some, {} of them wrong on purpose",
        a.options, a.cases, f.generated, a.invalid
    );
    if a.pairs > 0 {
        text.push_str(&format!(
            "; {} of {} pairs of options ran together",
            a.pairs_run, a.pairs
        ));
    }
    if a.no_input_word > 0 {
        text.push_str(&format!(
            "; {} had no word in the input for {{input_word}} and took {{word}}",
            a.no_input_word
        ));
    }
    Some(text)
}

/// A failing case: where it came from, what fails like it, and how the programs differ on it.
pub(super) struct Shown<'a> {
    pub(super) about: Vec<String>,
    pub(super) problems: &'a [String],
    pub(super) first_diff: Option<&'a FirstDiff>,
}

/// A failing case as reports show it. A shrunk input takes the place of the generated one, since it
/// is the one that was saved and the one that can be read.
pub(super) fn shown<'a>(r: &DiffReport, c: &'a CaseResult) -> Shown<'a> {
    let mut about: Vec<String> = r.group_text(c).into_iter().collect();
    about.extend(known::about(r, c));
    if let Some(n) = &c.by_name {
        about.push(format!(
            "{} differs only in the name the program was called by: old `{}`, new `{}`",
            n.stream, n.old, n.new
        ));
    }
    let shrunk = c.fuzz.as_ref().and_then(|z| z.shrunk.as_ref());
    if let Some(z) = &c.fuzz {
        about.push(format!("from {}: {}", z.from, z.mutations.join(", ")));
        let args = shrunk.and_then(|s| s.args.as_ref()).or(z.args.as_ref());
        about.extend(args.map(|a| format!("arguments: {a}")));
        if let Some(Shrunk {
            options_from: Some(from),
            options_to: Some(to),
            ..
        }) = shrunk
            && from != to
        {
            about.push(format!("arguments shrunk from {from} groups to {to}"));
        }
        about.extend(
            z.invalid_args
                .as_ref()
                .map(|why| format!("the arguments are wrong on purpose: {why}")),
        );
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
        about.extend(z.saved.as_ref().map(|path| match args {
            Some(_) => format!("saved in {path}, and the case that replays it in {path}.case.toml"),
            None => format!("saved in {path}"),
        }));
    }
    Shown {
        about,
        problems: shrunk.map_or(&c.problems, |s| &s.problems),
        first_diff: shrunk.map_or(c.first_diff.as_ref(), |s| s.first_diff.as_ref()),
    }
}

/// The ways of failing listed after the cases, or in the Markdown table, one line each. More than these, and they are no summary.
pub(super) const MORE_WAYS: usize = 20;

/// What to say about the failing cases that are not listed, when there are any.
pub(super) fn omitted(r: &DiffReport, show: usize) -> Option<String> {
    let rest = r.failed.checked_sub(show).filter(|n| *n > 0)?;
    let ways = r.groups.len().saturating_sub(show);
    Some(match ways {
        0 => format!("{rest} more, each like one of these"),
        1 => format!("{rest} more, with 1 more way to fail"),
        n => format!("{rest} more, with {n} more ways to fail"),
    })
}

/// The ways of failing that no listed case shows.
pub(super) fn other_ways(r: &DiffReport, show: usize) -> &[FailureGroup] {
    let rest = r.groups.get(show..).unwrap_or_default();
    &rest[..rest.len().min(MORE_WAYS)]
}
