//! `[[diff.compare]]`: outputs that are the same although their bytes are not, such as JSON with its
//! keys in another order. Without an entry for it, an output is compared byte for byte.

mod evidence;
mod json;
mod keys;
mod lines;
mod matching;
mod notes;
mod number;
mod parse;
mod path;
#[cfg(test)]
mod tests;
mod walk;

pub(crate) use evidence::{compare_rules, hides_all, json_rules, spots};
pub use notes::CompareNotes;
pub(super) use notes::Notes;
pub use path::JsonPath;
pub(crate) use walk::Forgiven;

use super::accept::Hash;
use super::cases::clean;
use super::compare::{Deviation, first_diff, line_deviation, masked, normalize};
use super::select::glob;
use super::show::{clip, pair, visible};
use super::{DiffOptions, FirstDiff};
use anyhow::{Context, Result, bail};
use json::{Item, Reading};
use regex::Regex;
use std::borrow::Cow;
use walk::{Found, Walk};

/// What an output is read as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Values, whatever their layout and the order of the keys. Text around them counts as it is.
    Json,
    /// Lines in any order.
    SortedLines,
    /// Lines in their order, as without an entry. For the cases that another entry should not cover.
    Text,
}

/// A tolerance that accepts nothing, not even the one for all outputs.
const NO_TOLERANCE: f64 = -1.0;

impl Format {
    /// As the contract writes it.
    pub(crate) fn name(self) -> &'static str {
        match self {
            Format::Json => "json",
            Format::SortedLines => "sorted-lines",
            Format::Text => "text",
        }
    }
}

/// Names, or patterns where `*` is any text and `?` one character. A directory covers what is in it.
#[derive(Debug, Clone)]
struct Pattern {
    text: String,
    matchers: [Regex; 2],
}

impl Pattern {
    fn new(text: &str) -> Result<Self> {
        let inside = format!("{}/*", text.trim_end_matches('/'));
        Ok(Pattern {
            text: text.to_string(),
            matchers: [glob(text)?, glob(&inside)?],
        })
    }

    fn covers(&self, name: &str) -> bool {
        let name = clean(name);
        self.matchers.iter().any(|m| m.is_match(&name))
    }
}

/// An entry of the contract: how to compare some outputs.
#[derive(Debug, Clone)]
pub struct CompareAs {
    pub format: Format,
    /// `None`: every case.
    case: Option<Pattern>,
    /// `stdout`, `stderr` or a file, as the reports show it. `None`: all of them.
    output: Option<Pattern>,
    /// Values that may differ. They have to be there on both sides, or on neither.
    pub ignore: Vec<JsonPath>,
    /// Lists whose elements may come in any order.
    pub unordered: Vec<JsonPath>,
    /// Instead of [`DiffOptions::float_tolerance`].
    pub float_tolerance: Option<f64>,
}

/// How an output of a file is called, next to `stdout` and `stderr`.
pub(crate) fn file_output(path: &str) -> String {
    format!("file {path}")
}

impl CompareAs {
    pub fn new(format: Format, case: Option<&str>, output: Option<&str>) -> Result<Self> {
        for (key, text) in [("case", case), ("output", output)] {
            if text.is_some_and(|t| t.trim().is_empty()) {
                bail!("`{key}` is empty: leave it out to cover them all");
            }
        }
        Ok(CompareAs {
            format,
            case: case.map(Pattern::new).transpose()?,
            output: output.map(Pattern::new).transpose()?,
            ignore: Vec::new(),
            unordered: Vec::new(),
            float_tolerance: None,
        })
    }

    pub fn paths(mut self, ignore: &[String], unordered: &[String]) -> Result<Self> {
        if self.format != Format::Json && !(ignore.is_empty() && unordered.is_empty()) {
            bail!("`ignore` and `unordered` are paths into JSON: they need as = \"json\"");
        }
        let read = |paths: &[String]| -> Result<Vec<JsonPath>> {
            paths.iter().map(|p| JsonPath::new(p)).collect()
        };
        self.ignore = read(ignore).context("ignore")?;
        self.unordered = read(unordered).context("unordered")?;
        Ok(self)
    }

    fn covers_case(&self, name: &str) -> bool {
        self.case.as_ref().is_none_or(|p| p.covers(name))
    }

    fn covers(&self, output: &str) -> bool {
        let Some(pattern) = &self.output else {
            return true;
        };
        match output.strip_prefix("file ") {
            Some(path) => pattern.covers(path),
            None => pattern.text == output,
        }
    }

    /// Where it applies, for the reports: ` in tests/api, stdout`. Empty for an entry without limits.
    pub(crate) fn scope(&self) -> String {
        let limits: Vec<&str> = [&self.case, &self.output]
            .into_iter()
            .flatten()
            .map(|p| p.text.as_str())
            .collect();
        match limits.is_empty() {
            true => String::new(),
            false => format!(" in {}", limits.join(", ")),
        }
    }

    /// An output as this entry reads it.
    fn read(&self, bytes: &[u8], opts: &DiffOptions) -> Reading {
        let mut reading = Reading::of(masked(bytes, opts));
        let paths: Vec<&JsonPath> = self.ignore.iter().chain(&self.unordered).collect();
        if paths.is_empty() {
            return reading;
        }
        let mut marks = Vec::new();
        for item in &reading.items {
            if let Item::Json(root) = item {
                path::find(&reading, *root, &paths, |node, path| {
                    let ignored = path < self.ignore.len();
                    marks.push((node, ignored));
                    !ignored
                });
            }
        }
        for (node, ignored) in marks {
            let node = &mut reading.nodes[node as usize];
            node.ignored |= ignored;
            node.unordered |= !ignored;
        }
        reading
    }
}

impl DiffOptions {
    /// The options for one case: only the entries of the contract that cover it. A generated case
    /// goes by the name of the one it was made from.
    pub(crate) fn for_case(&self, name: &str) -> Cow<'_, DiffOptions> {
        if self.compare.iter().all(|c| c.covers_case(name)) {
            return Cow::Borrowed(self);
        }
        let mut own = self.clone();
        own.compare.retain(|c| c.covers_case(name));
        Cow::Owned(own)
    }

    /// The entry for an output, of these options for a case. The last one that covers it, and no
    /// other: an entry for a few cases can be stricter than the one for all of them.
    pub(crate) fn compare_as(&self, output: &str) -> Option<&CompareAs> {
        self.compare.iter().rfind(|c| c.covers(output))
    }

    pub(crate) fn tolerance_for(&self, output: &str) -> Option<f64> {
        self.compare_as(output)
            .and_then(|c| c.float_tolerance)
            .or(self.float_tolerance)
            .filter(|t| *t >= 0.0)
    }
}

/// Two outputs, as an entry reads them.
enum Sides {
    Json(Reading, Reading),
    /// The lines of both, and what is not JSON when that is what they should be.
    Lines([Vec<Vec<u8>>; 2], Option<String>),
}

/// Read both outputs as JSON, unless one of them is not. A log with JSON lines on both sides is
/// compared line by line, but one document against something else is not worth taking apart.
fn read(entry: &CompareAs, old: &[u8], new: &[u8], opts: &DiffOptions) -> Sides {
    let text = |bytes: &[u8]| normalize(&masked(bytes, opts), opts.ignore_trailing_whitespace);
    if entry.format != Format::Json {
        return Sides::Lines([text(old), text(new)], None);
    }
    let (a, b) = (entry.read(old, opts), entry.read(new, opts));
    let one_document = |r: &Reading| r.error.is_none() && r.items.len() == 1;
    let comparable = match (a.error, b.error) {
        (None, None) => true,
        _ => a.has_json() && b.has_json() && !one_document(&a) && !one_document(&b),
    };
    if comparable {
        Sides::Json(a, b)
    } else {
        Sides::Lines([text(old), text(new)], not_json(&a, &b))
    }
}

/// Which side is not JSON, when the other one is.
fn not_json(old: &Reading, new: &Reading) -> Option<String> {
    let (who, why) = match (old.why(), new.why()) {
        (Some(why), None) => ("old", why),
        (None, Some(why)) => ("new", why),
        _ => return None,
    };
    Some(format!("not JSON in {who} ({why})"))
}

/// Where two outputs differ first.
pub(super) fn difference(
    entry: &CompareAs,
    stream: &str,
    old: &[u8],
    new: &[u8],
    opts: &DiffOptions,
) -> Option<FirstDiff> {
    let tolerance = opts.tolerance_for(stream);
    match read(entry, old, new, opts) {
        Sides::Lines([old, new], why) => {
            let found = match entry.format {
                Format::SortedLines => lines::first_diff(stream, &old, &new, tolerance),
                Format::Json | Format::Text => first_diff(stream, &old, &new, tolerance),
            };
            found.map(|d| FirstDiff { why, ..d })
        }
        Sides::Json(old, new) => {
            let mut first = None;
            Walk::new(&old, &new, tolerance, opts.ignore_trailing_whitespace).run(&mut |found| {
                first = describe(stream, &old, &new, &found);
                first.is_none()
            });
            first
        }
    }
}

/// `None` for numbers within the tolerance: no difference.
fn describe(stream: &str, old: &Reading, new: &Reading, found: &Found) -> Option<FirstDiff> {
    let sides = [old, new];
    let (at, path, shown, why) = match *found {
        Found::Close { .. } => return None,
        Found::Value { old: a, new: b, .. } => {
            let (side, node) = a.map(|a| (old, a)).or_else(|| b.map(|b| (new, b)))?;
            let value = |i: usize, node: Option<u32>| {
                node.map_or_else(|| b"<missing>".to_vec(), |node| compact(sides[i].raw(node)))
            };
            let shown = pair(Some(&value(0, a)), Some(&value(1, b)));
            let path = clip(&visible(path::show(side, node).as_bytes()));
            let at = side.line_of(side.start(node));
            (at, Some(path), shown, None)
        }
        Found::Item {
            old: a,
            new: b,
            index,
        } => {
            let text = |i: usize, item: Option<Item>| item.map(|x| compact_item(sides[i], x));
            let shown = pair(text(0, a).as_ref(), text(1, b).as_ref());
            // Text where the other side has a value: what is wrong with it is the news.
            let mixed = matches!(
                (a, b),
                (Some(Item::Json(_)), Some(Item::Text(..)))
                    | (Some(Item::Text(..)), Some(Item::Json(_)))
            );
            let why = mixed.then(|| not_json(old, new)).flatten();
            let line = match (a, b) {
                (Some(Item::Text(at, _)), _) => old.line_of(at),
                (Some(Item::Json(root)), _) => old.line_of(old.start(root)),
                (None, Some(Item::Text(at, _))) => new.line_of(at),
                (None, Some(Item::Json(root))) => new.line_of(new.start(root)),
                (None, None) => index + 1,
            };
            (line, None, shown, why)
        }
    };
    Some(FirstDiff {
        stream: stream.to_string(),
        line: at,
        offset: None,
        path,
        why,
        old: shown.0,
        new: shown.1,
    })
}

fn compact_item(reading: &Reading, item: Item) -> Vec<u8> {
    match item {
        Item::Json(_) => compact(reading.item_text(item)),
        Item::Text(..) => reading.item_text(item).to_vec(),
    }
}

/// The start of a value on one line: a document that differs as a whole can be long.
fn compact(raw: &[u8]) -> Vec<u8> {
    const MAX: usize = 4096;
    if !matches!(raw.first(), Some(b'{' | b'[')) {
        return raw.to_vec();
    }
    let mut out = Vec::new();
    let (mut quoted, mut escaped) = (false, false);
    for b in raw {
        if !quoted && b.is_ascii_whitespace() {
            continue;
        }
        out.push(*b);
        if escaped {
            escaped = false;
        } else if *b == b'\\' {
            escaped = true;
        } else if *b == b'"' {
            quoted = !quoted;
        }
        if out.len() >= MAX && (*b < 0x80 || *b >= 0xc0) {
            break;
        }
    }
    out
}

/// What the match of two outputs needed besides the paths of the entry.
pub(crate) fn forgiven(
    entry: &CompareAs,
    stream: &str,
    old: &[u8],
    new: &[u8],
    opts: &DiffOptions,
) -> Forgiven {
    if entry.format != Format::Json || old == new {
        return Forgiven::default();
    }
    let Sides::Json(old, new) = read(entry, old, new, opts) else {
        return Forgiven::default();
    };
    let tolerance = opts.tolerance_for(stream);
    let mut walk = Walk::new(&old, &new, tolerance, opts.ignore_trailing_whitespace);
    walk.run(&mut |_| true);
    walk.forgiven
}

/// The two numbers furthest apart that the tolerance accepted.
pub(super) fn deviation(
    entry: &CompareAs,
    case: &str,
    stream: &str,
    old: &[u8],
    new: &[u8],
    opts: &DiffOptions,
) -> Option<Deviation> {
    let tolerance = Some(opts.tolerance_for(stream)?);
    match read(entry, old, new, opts) {
        Sides::Lines([old, new], _) if entry.format == Format::SortedLines => {
            let pairs = lines::pairs(&old, &new, tolerance);
            let matched = pairs
                .iter()
                .enumerate()
                .filter_map(|(i, j)| Some((i, (*j)?)));
            Deviation::largest(
                case,
                stream,
                matched.map(|(i, j)| (i, &old[i][..], &new[j][..])),
            )
        }
        Sides::Lines([old, new], _) => line_deviation(case, stream, &old, &new),
        Sides::Json(old, new) => {
            let mut close = Vec::new();
            let trim = opts.ignore_trailing_whitespace;
            Walk::new(&old, &new, tolerance, trim).run(&mut |found| {
                if let Found::Close { old, new } = found {
                    close.push((old, new));
                }
                true
            });
            let numbers = close
                .iter()
                .map(|(a, b)| (*a as usize, old.raw(*a), new.raw(*b)));
            let mut found = Deviation::largest(case, stream, numbers)?;
            // The position of a value is its node here: say where that is.
            let node = u32::try_from(found.line - 1).ok()?;
            found.line = old.line_of(old.start(node));
            found.path = Some(path::show(&old, node));
            Some(found)
        }
    }
}

/// Identifies how two outputs differ, whatever the order of what has none. `None`: they don't.
pub(super) fn fingerprint(
    entry: &CompareAs,
    stream: &str,
    old: &[u8],
    new: &[u8],
    opts: &DiffOptions,
) -> Option<u64> {
    difference(entry, stream, old, new, opts)?;
    let tolerance = opts.tolerance_for(stream);
    match read(entry, old, new, opts) {
        Sides::Lines([old, new], _) => Some(match entry.format {
            Format::SortedLines => lines::fingerprint(&old, &new, tolerance),
            Format::Json | Format::Text => {
                let mut hash = Hash::new();
                hash.add_lines(stream, &old, &new, tolerance);
                hash.value()
            }
        }),
        Sides::Json(old, new) => {
            let mut all = Vec::new();
            let trim = opts.ignore_trailing_whitespace;
            let mut walk = Walk::new(&old, &new, tolerance, trim).for_fingerprint();
            walk.run(&mut |found| {
                all.push(found);
                true
            });
            let sum = all.iter().fold(0u64, |sum, found| {
                let mut hash = Hash::new();
                match *found {
                    Found::Close { .. } => return sum,
                    Found::Value {
                        old: a,
                        new: b,
                        place,
                    } => {
                        hash.add(Some(&place.to_be_bytes()));
                        hash.add(Some(&walk.exact(0, a).to_be_bytes()));
                        hash.add(Some(&walk.exact(1, b).to_be_bytes()));
                    }
                    Found::Item {
                        old: a,
                        new: b,
                        index,
                    } => {
                        hash.add(Some(index.to_string().as_bytes()));
                        for (side, (reading, item)) in [(&old, a), (&new, b)].iter().enumerate() {
                            match item {
                                Some(Item::Json(root)) => {
                                    hash.add(Some(&walk.exact(side, Some(*root)).to_be_bytes()));
                                }
                                Some(text) => hash.add(Some(reading.item_text(*text))),
                                None => hash.add(None),
                            }
                        }
                    }
                }
                sum.wrapping_add(hash.value())
            });
            Some(sum)
        }
    }
}
