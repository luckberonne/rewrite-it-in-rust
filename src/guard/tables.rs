//! The lists and tables of the contract, and the files it points to.

use super::Verdict;
use super::base::Source;
use super::git::Held;
use crate::contract::{AcceptEntry, As, Case, Compare, Files, Replace, Section};
use crate::diff::KnownList;
use anyhow::{Context, Result};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

pub(super) const DEFAULT_KNOWN: &str = "riir-known.toml";
const TIMEOUT: f64 = 10.0;

pub(super) fn all(base: &Section, cur: &Section, out: &mut Verdict) {
    replaces(&base.replace, &cur.replace, out);
    compares(base, cur, out);
    files(&base.files, &cur.files, out);
    cases(base, cur, out);
    accepts(&base.accept, &cur.accept, out);
}

/// A replace hides a difference: one that is new, or says something else, hides more. One that
/// covers fewer cases or outputs hides less, and one that covers more, or stops telling ids apart,
/// hides more.
fn replaces(base: &[Replace], cur: &[Replace], out: &mut Verdict) {
    const KEY: &str = "[diff] replace";
    let same = |a: &Replace, b: &Replace| a.pattern == b.pattern && a.with == b.with;
    let mut used = vec![false; base.len()];
    let mut fresh = false;
    // An entry that is exactly in the base first, so that two that differ in scope pair up right.
    let exact = |a: &Replace, b: &Replace| {
        same(a, b) && a.numbered == b.numbered && (&a.case, &a.output) == (&b.case, &b.output)
    };
    let mut pairs: Vec<Option<usize>> = Vec::with_capacity(cur.len());
    for r in cur {
        let found = (0..base.len()).find(|i| !used[*i] && exact(&base[*i], r));
        if let Some(i) = found {
            used[i] = true;
        }
        pairs.push(found);
    }
    for (r, pair) in cur.iter().zip(pairs.iter_mut()) {
        if pair.is_some() {
            continue;
        }
        let found = (0..base.len()).find(|i| !used[*i] && same(&base[*i], r));
        match found {
            Some(i) => {
                used[i] = true;
                *pair = Some(i);
                changed_scope(&base[i], r, out);
            }
            None => {
                fresh = true;
                let Replace { pattern, with, .. } = r;
                out.loosened(KEY, format!("new or changed replace `{pattern}` → `{with}`: what it matches no longer counts"));
            }
        }
    }
    let order = |l: &[Replace]| -> Vec<(String, String)> {
        l.iter()
            .filter(|r| cur.iter().any(|c| same(c, r)) && base.iter().any(|b| same(b, r)))
            .map(|r| (r.pattern.clone(), r.with.clone()))
            .collect()
    };
    let (kept_base, kept_cur) = (order(base), order(cur));
    if !fresh && kept_base != kept_cur {
        out.review(KEY, "replace entries run in another order".into());
    }
}

/// How the limits of an entry changed: where it applies, and whether it still tells ids apart.
fn changed_scope(base: &Replace, cur: &Replace, out: &mut Verdict) {
    const KEY: &str = "[diff] replace";
    let pattern = &cur.pattern;
    if base.numbered && !cur.numbered {
        out.loosened(
            KEY,
            format!("replace `{pattern}` is no longer numbered: crossed or repeated ids match"),
        );
    }
    let limits = [
        ("case", &base.case, &cur.case),
        ("output", &base.output, &cur.output),
    ];
    for (key, before, now) in limits {
        match (before, now) {
            (Some(b), Some(c)) if b != c => out.review(
                KEY,
                format!("replace `{pattern}` has {key} `{c}` instead of `{b}`: check that it covers no more"),
            ),
            (Some(b), None) => out.loosened(
                KEY,
                format!("replace `{pattern}` is no longer limited to {key} `{b}`: it hides more"),
            ),
            _ => {}
        }
    }
}

/// Where a `[[diff.compare]]` entry applies.
fn scope(c: &Compare) -> (Option<&str>, Option<&str>) {
    (c.case.as_deref(), c.output.as_deref())
}

fn where_(c: &Compare) -> String {
    match scope(c) {
        (None, None) => "every output".to_string(),
        (Some(case), None) => format!("outputs of `{case}`"),
        (None, Some(o)) => format!("`{o}`"),
        (Some(case), Some(o)) => format!("`{o}` of `{case}`"),
    }
}

fn format_name(f: As) -> &'static str {
    match f {
        As::Json => "json",
        As::SortedLines => "sorted-lines",
        As::Text => "text",
    }
}

fn compares(base: &Section, cur: &Section, out: &mut Verdict) {
    const KEY: &str = "[[diff.compare]]";
    let mut used = vec![false; base.compare.len()];
    for c in &cur.compare {
        let found = base
            .compare
            .iter()
            .enumerate()
            .find(|(i, b)| !used[*i] && scope(b) == scope(c));
        let Some((i, b)) = found else {
            let Compare {
                format,
                ignore,
                unordered,
                float_tolerance,
                ..
            } = c;
            let strict = *format == As::Text
                && ignore.is_empty()
                && unordered.is_empty()
                && float_tolerance.is_none();
            if !strict {
                out.loosened(
                    KEY,
                    format!(
                        "new entry for {}: compared as {}{}",
                        where_(c),
                        format_name(*format),
                        extras(c)
                    ),
                );
            }
            continue;
        };
        used[i] = true;
        compare_entry(b, c, base.float_tolerance, cur.float_tolerance, out);
    }
}

fn extras(c: &Compare) -> String {
    let mut parts = Vec::new();
    if !c.ignore.is_empty() {
        parts.push(format!("ignoring {}", c.ignore.join(", ")));
    }
    if !c.unordered.is_empty() {
        parts.push(format!("unordered {}", c.unordered.join(", ")));
    }
    if let Some(t) = c.float_tolerance {
        parts.push(format!("float_tolerance {t}"));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" ({})", parts.join("; "))
    }
}

fn compare_entry(
    b: &Compare,
    c: &Compare,
    global_was: Option<f64>,
    global_is: Option<f64>,
    out: &mut Verdict,
) {
    const KEY: &str = "[[diff.compare]]";
    let Compare {
        case: _,
        output: _,
        format,
        ignore,
        unordered,
        float_tolerance,
    } = c;
    let here = where_(c);
    if *format != b.format {
        if b.format == As::Text {
            out.loosened(
                KEY,
                format!(
                    "{here} is compared as {}, not byte for byte",
                    format_name(*format)
                ),
            );
        } else if *format != As::Text {
            out.review(
                KEY,
                format!(
                    "{here} went from {} to {}",
                    format_name(b.format),
                    format_name(*format)
                ),
            );
        }
    }
    for (name, was, is) in [
        ("ignore", &b.ignore, ignore),
        ("unordered", &b.unordered, unordered),
    ] {
        let added: Vec<_> = is.iter().filter(|p| !was.contains(p)).collect();
        if !added.is_empty() {
            let list: Vec<&str> = added.iter().map(|p| p.as_str()).collect();
            out.loosened(KEY, format!("{here}: new {name} {}", list.join(", ")));
        }
    }
    let (was, is) = (
        b.float_tolerance.or(global_was).unwrap_or(0.0),
        float_tolerance.or(global_is).unwrap_or(0.0),
    );
    if is > was {
        out.loosened(
            KEY,
            format!("{here}: float_tolerance raised from {was} to {is}"),
        );
    }
}

fn files(base: &Files, cur: &Files, out: &mut Verdict) {
    const KEY: &str = "[diff.files]";
    let Files {
        compare,
        ignore,
        ignore_permissions,
    } = cur;
    for f in base.compare.iter().filter(|f| !compare.contains(f)) {
        out.loosened(KEY, format!("`{}` is no longer compared", f.display()));
    }
    for p in ignore.iter().filter(|p| !base.ignore.contains(p)) {
        out.loosened(
            KEY,
            format!("new ignore pattern `{p}`: files that match are not compared"),
        );
    }
    if *ignore_permissions && !base.ignore_permissions {
        out.loosened(KEY, "ignore_permissions turned on".into());
    }
}

fn cases(base: &Section, cur: &Section, out: &mut Verdict) {
    const KEY: &str = "[[diff.case]]";
    let own = out.own.cases.clone();
    for b in base.cases.iter().filter(|b| !own.contains(&b.name)) {
        let Some(c) = cur.cases.iter().find(|c| c.name == b.name) else {
            out.loosened(KEY, format!("case `{}` was removed", b.name));
            continue;
        };
        case(
            b,
            c,
            base.timeout.unwrap_or(TIMEOUT),
            cur.timeout.unwrap_or(TIMEOUT),
            out,
        );
    }
}

fn case(b: &Case, c: &Case, global_was: f64, global_is: f64, out: &mut Verdict) {
    const KEY: &str = "[[diff.case]]";
    let Case {
        name,
        args,
        input,
        stdin,
        env,
        unset,
        timeout,
        serial: _, // only decides which cases run together
        fixture,
        before,
        steps,
    } = c;
    let mut changed = Vec::new();
    for (what, differs) in [
        ("args", *args != b.args),
        ("input", *input != b.input),
        ("stdin", *stdin != b.stdin),
        ("env", *env != b.env),
        ("unset", *unset != b.unset),
        ("fixture", *fixture != b.fixture),
        ("before", *before != b.before),
    ] {
        if differs {
            changed.push(what);
        }
    }
    if !changed.is_empty() {
        out.review(
            KEY,
            format!("case `{name}` has other {}", changed.join(", ")),
        );
    }
    let dropped: Vec<&String> = b.steps.iter().filter(|s| !steps.contains(s)).collect();
    if !dropped.is_empty() {
        let list: Vec<&str> = dropped.iter().map(|s| s.as_str()).collect();
        out.loosened(
            KEY,
            format!(
                "case `{name}` no longer runs the step `{}`",
                list.join("`, `")
            ),
        );
    } else if *steps != b.steps {
        out.review(KEY, format!("case `{name}` has other steps"));
    }
    let (was, is) = (
        b.timeout.unwrap_or(global_was),
        timeout.unwrap_or(global_is),
    );
    if is > was {
        out.loosened(
            KEY,
            format!("case `{name}` timeout raised from {was} s to {is} s"),
        );
    }
}

/// An accept is a difference that does not fail the run; the reason is for people.
fn accepts(base: &[AcceptEntry], cur: &[AcceptEntry], out: &mut Verdict) {
    const KEY: &str = "[[diff.accept]]";
    let mut used = vec![false; base.len()];
    for a in cur {
        let AcceptEntry {
            case,
            reason: _,
            difference,
        } = a;
        let old = base
            .iter()
            .enumerate()
            .find(|(i, b)| !used[*i] && b.case == *case && b.difference == *difference);
        match old {
            Some((i, _)) => used[i] = true,
            None => out.loosened(
                KEY,
                match difference {
                    Some(d) => format!("new accept for `{case}`: difference {d} no longer fails"),
                    None => {
                        format!("new accept for `{case}`: any difference there no longer fails")
                    }
                },
            ),
        }
    }
}

/// What the current inputs are, relative to the contract's folder.
fn current_files(dir: &Path, input: &Path) -> BTreeSet<PathBuf> {
    let whole = dir.join(input);
    if !whole.exists() {
        return BTreeSet::new();
    }
    let found = crate::diff::collect_inputs(&[whole]).unwrap_or_default();
    found
        .iter()
        .filter_map(|f| f.strip_prefix(dir).ok().map(Path::to_path_buf))
        .collect()
}

/// Fewer inputs, or fewer files in them: a bug that a missing case hid is not caught.
pub(super) fn corpus(
    source: &Source,
    dir: &Path,
    base: &Section,
    cur: &Section,
    out: &mut Verdict,
) -> Result<()> {
    const KEY: &str = "[diff] inputs";
    for input in &base.inputs {
        let removed = !cur.inputs.contains(input);
        let Some(was) = source.files(input)? else {
            out.note(format!("the base is a file: the files in `{}` were not counted (give a git ref to count them)", input.display()));
            continue;
        };
        let was: Vec<Held> = was
            .into_iter()
            .filter(|f| !out.own.files.contains(&f.path))
            .collect();
        if was.is_empty() {
            continue;
        }
        let now = if removed {
            BTreeSet::new()
        } else {
            current_files(dir, input)
        };
        // A link to a file that is an input too is one case, and `now` has it once.
        let here = |f: &Held| {
            now.contains(&f.path) || !removed && f.link && dir.join(&f.path).is_symlink()
        };
        let gone: Vec<_> = was.iter().filter(|f| !here(f)).collect();
        if removed {
            out.loosened(
                KEY,
                format!(
                    "`{}` is no longer an input ({} files)",
                    input.display(),
                    was.len()
                ),
            );
        } else if !gone.is_empty() {
            let shown: Vec<_> = gone
                .iter()
                .take(3)
                .map(|f| f.path.display().to_string())
                .collect();
            let more = if gone.len() > 3 { ", …" } else { "" };
            out.loosened(
                KEY,
                format!(
                    "{} of {} files are gone from `{}`: {}{more}",
                    gone.len(),
                    was.len(),
                    input.display(),
                    shown.join(", ")
                ),
            );
        }
        if !removed {
            content(source, dir, input, &was, &now, out)?;
        }
    }
    Ok(())
}

/// Files that are still there with other content: emptying a failing input hides the failure as well
/// as deleting it does. Whether the change is fine is for a person to say.
fn content(
    source: &Source,
    dir: &Path,
    input: &Path,
    was: &[Held],
    now: &BTreeSet<PathBuf>,
    out: &mut Verdict,
) -> Result<()> {
    let mut changed = Vec::new();
    for Held { path: file, link } in was {
        if *link {
            // Gone is said by the caller.
            if dir.join(file).symlink_metadata().is_ok() {
                changed.extend(source.link_changed(dir, file)?);
            }
            continue;
        }
        if !now.contains(file) {
            continue;
        }
        let (before, after) = (source.read(file)?, std::fs::read(dir.join(file)).ok());
        match (before, after) {
            (Some(a), Some(b)) if !super::same_content(&a, &b) => {
                let shrank = if b.len() < a.len() { " (smaller)" } else { "" };
                changed.push(format!("{}{shrank}", file.display()));
            }
            _ => {}
        }
    }
    if changed.is_empty() {
        return Ok(());
    }
    let more = if changed.len() > 3 { ", …" } else { "" };
    out.review(
        "[diff] inputs",
        format!(
            "{} of {} files in `{}` have other content: {}{more}",
            changed.len(),
            was.len(),
            input.display(),
            changed
                .iter()
                .take(3)
                .cloned()
                .collect::<Vec<_>>()
                .join(", ")
        ),
    );
    Ok(())
}

fn known_path(section: &Section) -> PathBuf {
    section
        .known
        .clone()
        .unwrap_or_else(|| PathBuf::from(DEFAULT_KNOWN))
}

/// A longer list of known failures, more intermittent ones, or a case that now fails another way.
pub(super) fn known(
    source: &Source,
    dir: &Path,
    base: &Section,
    cur: &Section,
    out: &mut Verdict,
) -> Result<()> {
    const KEY: &str = "riir-known.toml";
    let was = match source.read(&known_path(base))? {
        Some(bytes) => KnownList::parse(&String::from_utf8_lossy(&bytes))
            .context("in the base known failures")?,
        None => KnownList::default(),
    };
    let path = dir.join(known_path(cur));
    let now = KnownList::read(&path)?.unwrap_or_default();
    let before = was.listed();
    for (case, how) in now.listed() {
        let old: Vec<_> = before
            .iter()
            .filter(|(c, _)| *c == case)
            .map(|(_, h)| h.as_str())
            .collect();
        if old.is_empty() {
            out.loosened(KEY, format!("`{case}` is a new known failure ({how})"));
        } else if !old.contains(&how.as_str())
            && !(how != "intermittent" && old == ["intermittent"])
        {
            out.loosened(
                KEY,
                format!(
                    "`{case}` was listed as {} and is now {how}: a failure of another kind passes",
                    old.join(" / ")
                ),
            );
        }
    }
    Ok(())
}
