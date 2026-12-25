//! Reading the options a program documents in its help text.
//!
//! There is no standard: GNU, argparse, click, clap, commander, optparse and Go's `flag` all lay
//! it out differently. This reads only what is the same in all of them (a line that starts with a
//! dash, names separated by commas, `|`, `/` or spaces, a value written as `=FILE`, `<file>`,
//! `[arg]` or a type word) and counts the lines that start like an option and could not be read,
//! so that a wrong table is never taken for the whole one.

use regex::Regex;
use serde::Serialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// One documented option, with every name it has: `-f` and `--file`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Opt {
    /// As written, with the dashes. `--[no-]color` gives `--color` and `--no-color`.
    pub names: Vec<String>,
    /// What it takes, as the help writes it (`FILE`, `<n>`, `string`).
    pub value: Option<String>,
    /// The value may be left out (`--color[=WHEN]`, `-I[PATTERN]`).
    pub value_optional: bool,
    /// What the help says about it, on one line.
    pub text: String,
}

/// What was read from one help text.
#[derive(Debug, Default)]
pub struct Parsed {
    pub options: Vec<Opt>,
    /// Lines that start like an option and were not understood, as they are written.
    pub unread: Vec<String>,
}

/// A line that has passed the first look, with where it is.
struct Line {
    at: usize,
    indent: usize,
    opt: Opt,
}

/// How far to the right of the usual column an option may start. GNU programs write long-only
/// options four columns after the ones that have a short name.
const SLACK: usize = 4;

/// The longest description kept for an option: what is needed to tell what it does.
const TEXT_LINES: usize = 4;

/// Colors and the links that GNU programs write on a terminal (`ESC ] 8 ;; url ESC \\`).
fn ansi() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new("\u{1b}\\[[0-9;?]*[A-Za-z]|\u{1b}\\][^\u{7}\u{1b}]*(\u{7}|\u{1b}\\\\)")
            .expect("a fixed pattern")
    })
}

pub fn parse(help: &str) -> Parsed {
    let clean = ansi().replace_all(help, "");
    let lines: Vec<&str> = clean.lines().collect();
    let mut found = Vec::new();
    let mut unread = Vec::new();
    // Where the description of the last option starts: a wrapped line of it may start with `--`.
    // Only for argparse, which wraps a description wherever the words fall. Elsewhere such a
    // line may be an option in an odd place, and is counted as unread.
    let argparse = is_argparse(&lines);
    let mut wrapped = Wrapped::default();
    for (at, line) in lines.iter().enumerate() {
        let trimmed = line.trim_start();
        if wrapped.takes(line) || !starts_like_option(trimmed) {
            continue;
        }
        let read = option(trimmed);
        if argparse && read.is_some() {
            wrapped = Wrapped::after(line, &lines[at + 1..]);
        }
        match read {
            Some(opt) => found.push(Line {
                at,
                indent: indent(line),
                opt,
            }),
            None => unread.push(trimmed.trim_end().to_string()),
        }
    }
    let usual = usual_indent(&found);
    let (kept, far): (Vec<Line>, Vec<Line>) =
        found.into_iter().partition(|l| l.indent <= usual + SLACK);
    // Far to the right it is part of a description that happens to start with a dash.
    unread.extend(far.iter().map(|l| lines[l.at].trim().to_string()));
    let starts: Vec<usize> = kept.iter().map(|l| l.at).collect();
    let mut options: Vec<Opt> = kept
        .into_iter()
        .map(|l| describe(l, &lines, &starts))
        .collect();
    super::usage::add(&lines, &mut options);
    Parsed { options, unread }
}

fn is_argparse(lines: &[&str]) -> bool {
    lines.iter().any(|l| l.starts_with("usage: "))
        && lines
            .iter()
            .any(|l| matches!(l.trim_end(), "options:" | "optional arguments:"))
}

/// The column of the description of an option, while its lines go on.
#[derive(Default)]
struct Wrapped(Option<usize>);

impl Wrapped {
    /// From the line of the option: the column of the text beside it, or of the line under it
    /// when that one is indented well past it.
    fn after(line: &str, rest: &[&str]) -> Self {
        let (_, text) = split_spec(line.trim_start());
        if !text.is_empty() {
            return Wrapped(line.trim_end().len().checked_sub(text.len()));
        }
        let under = rest
            .first()
            .filter(|next| !starts_like_option(next.trim_start()));
        Wrapped(
            under
                .map(|next| indent(next))
                .filter(|i| *i > indent(line) + SLACK),
        )
    }

    /// Is this line more of that description? One that is not ends it.
    fn takes(&mut self, line: &str) -> bool {
        let goes_on =
            !line.trim().is_empty() && self.0.is_some_and(|column| indent(line) == column);
        if !goes_on && self.0.is_some_and(|column| indent(line) < column) {
            self.0 = None;
        }
        goes_on && starts_like_option(line.trim_start())
    }
}

pub(super) fn indent(line: &str) -> usize {
    line.chars()
        .take_while(|c| c.is_whitespace())
        .map(|c| if c == '\t' { 8 } else { 1 })
        .sum()
}

/// The indent that most options have. On a tie, the smaller.
fn usual_indent(lines: &[Line]) -> usize {
    let mut count: BTreeMap<usize, usize> = BTreeMap::new();
    for l in lines {
        *count.entry(l.indent).or_default() += 1;
    }
    count
        .into_iter()
        .max_by_key(|&(indent, n)| (n, std::cmp::Reverse(indent)))
        .map_or(0, |(indent, _)| indent)
}

/// A line that starts with one or two dashes and then something that is not a space or a dash.
/// What is not an option after all (`-)`) is then counted as unread, not skipped.
pub(super) fn starts_like_option(line: &str) -> bool {
    let rest = line.trim_start_matches('-');
    let dashes = line.len() - rest.len();
    (1..=2).contains(&dashes) && rest.chars().next().is_some_and(|c| !c.is_whitespace())
}

/// The text of the option, on the lines under it, that are indented further and are not options.
fn describe(line: Line, lines: &[&str], starts: &[usize]) -> Opt {
    let mut opt = line.opt;
    for (at, next) in lines.iter().enumerate().skip(line.at + 1) {
        let continues = !next.trim().is_empty()
            && indent(next) > line.indent
            && !starts.contains(&at)
            && (!starts_like_option(next.trim_start()) || indent(next) > line.indent + SLACK);
        if !continues || at > line.at + TEXT_LINES {
            break;
        }
        if !opt.text.is_empty() {
            opt.text.push(' ');
        }
        opt.text.push_str(next.trim());
    }
    opt
}

/// The part of a line before the description: they are separated by two spaces or a tab, unless
/// the two spaces follow a comma, as in `-a,  --all`.
fn split_spec(line: &str) -> (&str, &str) {
    let mut from = 0;
    loop {
        let rest = &line[from..];
        let gap = match (rest.find('\t'), rest.find("  ")) {
            (Some(tab), Some(spaces)) => Some(tab.min(spaces)),
            (tab, spaces) => tab.or(spaces),
        };
        let Some(gap) = gap else {
            return (line.trim_end(), "");
        };
        let at = from + gap;
        if line[..at].ends_with([',', '|', '/']) {
            from = at + 1;
            continue;
        }
        return (&line[..at], line[at..].trim());
    }
}

/// The options on one line, `None` when the line starts like one and is not understood.
fn option(line: &str) -> Option<Opt> {
    let (spec, text) = split_spec(line);
    let mut names = Vec::new();
    let mut value: Option<(String, bool)> = None;
    for (n, alt) in alternatives(spec).into_iter().enumerate() {
        let read = alternative(&alt);
        match read {
            Some((found, hint)) => {
                names.extend(found);
                value = value.or(hint);
            }
            // A piece that is not a name is a value (`[py33|py34]`) or prose: only the first
            // one must be a name.
            None if n == 0 => return None,
            None => {}
        }
    }
    if names.is_empty() {
        return None;
    }
    let (value, value_optional) = match value {
        Some((hint, optional)) => (Some(hint), optional),
        None => (None, false),
    };
    Some(Opt {
        names,
        value,
        value_optional,
        text: text.to_string(),
    })
}

/// `-a, --all` is two alternatives; so are `--fast / --safe` and `-h | --help`. A comma inside
/// `{a,b}` or `[x,y]` belongs to the value.
fn alternatives(spec: &str) -> Vec<String> {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| Regex::new(r"\s*,\s*|\s+\|\s+|\s+/\s+|\s+or\s+").expect("fixed"));
    let mut depth = 0_usize;
    let hidden: String = spec
        .chars()
        .map(|c| {
            match c {
                '{' | '[' | '<' => depth += 1,
                '}' | ']' | '>' => depth = depth.saturating_sub(1),
                _ => {}
            }
            if c == ',' && depth > 0 { COMMA } else { c }
        })
        .collect();
    re.split(&hidden)
        .map(|alt| alt.replace(COMMA, ","))
        .collect()
}

/// Stands for a comma that is not a separator while the spec is split.
const COMMA: char = '\u{1}';

type Names = (Vec<String>, Option<(String, bool)>);

/// The names in one alternative and the value it takes: `--file FILE`, `-h --help`, `-n=N`.
fn alternative(alt: &str) -> Option<Names> {
    let mut words = alt.split_whitespace();
    let (mut names, mut value) = name(words.next()?)?;
    let rest: Vec<&str> = words.collect();
    for (i, word) in rest.iter().enumerate() {
        if value.is_none() && word.starts_with('-') {
            // `-h --help`, with no comma (docopt).
            match name(word) {
                Some((more, hint)) => {
                    names.extend(more);
                    value = hint;
                }
                None => break,
            }
        } else if value.is_none() && hint_word(word, rest.len() == 1 && i == 0) {
            value = Some((word.trim_end_matches("...").to_string(), is_optional(word)));
            break;
        } else {
            break;
        }
    }
    Some((names, value))
}

fn is_optional(hint: &str) -> bool {
    hint.starts_with('[') && !hint.contains('|')
}

/// A word that says what the option takes: `<file>`, `[arg]`, `{a,b}`, `FILE`. A lowercase word
/// such as Go's `string` counts only when nothing else follows the name: elsewhere it is the first
/// word of a description that has only one space before it.
fn hint_word(word: &str, alone: bool) -> bool {
    let first = word.chars().next();
    let upper = word.chars().any(|c| c.is_ascii_uppercase())
        && !word.chars().any(|c| c.is_ascii_lowercase());
    matches!(first, Some('<' | '[' | '{'))
        || upper
        || (alone && first.is_some_and(char::is_alphabetic))
}

/// A name with its value, if it is attached: `--file=FILE`, `--color[=WHEN]`, `-I[PATTERN]`.
fn name(word: &str) -> Option<Names> {
    let body = word.trim_start_matches('-');
    let dashes = word.len() - body.len();
    if !(1..=2).contains(&dashes) {
        return None;
    }
    let (no_form, body) = match body.strip_prefix("[no-]") {
        Some(rest) => (true, rest),
        None => (false, body),
    };
    let end = body
        .char_indices()
        .find(|&(i, c)| {
            !(c.is_ascii_alphanumeric()
                || (i > 0 && "_.-".contains(c))
                || (i == 0 && "?.@+#:".contains(c)))
        })
        .map_or(body.len(), |(i, _)| i);
    let (stem, rest) = body.split_at(end);
    if stem.is_empty() || stem.ends_with('-') {
        return None;
    }
    let value = match rest {
        "" => None,
        _ => Some(attached(rest)?),
    };
    let dash = &word[..dashes];
    let mut names = vec![format!("{dash}{stem}")];
    if no_form {
        names.push(format!("{dash}no-{stem}"));
    }
    Some((names, value))
}

/// What follows a name in the same word, when it is a value.
fn attached(rest: &str) -> Option<(String, bool)> {
    if let Some(hint) = rest.strip_prefix('=') {
        return (!hint.is_empty()).then(|| (hint.to_string(), false));
    }
    if let Some(inner) = rest.strip_prefix("[=").and_then(|r| r.strip_suffix(']')) {
        return Some((inner.to_string(), true));
    }
    match rest.chars().next()? {
        '[' => Some((rest.to_string(), true)),
        '<' | '{' => Some((rest.to_string(), false)),
        _ => None,
    }
}
