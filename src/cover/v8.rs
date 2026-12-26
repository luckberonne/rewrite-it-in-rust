//! What Node.js writes in `NODE_V8_COVERAGE`: for each function, the parts of the source that ran.

use super::{FileCover, Function};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Deserialize)]
pub(super) struct Dump {
    #[serde(default)]
    result: Vec<Script>,
}

#[derive(Deserialize)]
struct Script {
    url: String,
    #[serde(default)]
    functions: Vec<Called>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Called {
    function_name: String,
    ranges: Vec<Range>,
}

/// Offsets in UTF-16 units.
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Range {
    start_offset: usize,
    end_offset: usize,
    count: u64,
}

/// `file:///a%20b.js` as a path.
fn path_of(url: &str) -> Option<PathBuf> {
    // The first script, when Node.js takes its types away, comes as a path.
    if Path::new(url).is_absolute() {
        return Some(url.into());
    }
    let rest = url.strip_prefix("file://")?;
    let mut bytes = Vec::with_capacity(rest.len());
    // `import("./a.mjs?x=1")`: in the name of a file they are written with %.
    let rest = rest.split(['?', '#']).next()?;
    let mut left = rest.as_bytes();
    while let Some((&b, after)) = left.split_first() {
        let hex = after
            .get(..2)
            .filter(|_| b == b'%')
            .and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match hex {
            Some(byte) => {
                bytes.push(byte);
                left = &after[2..];
            }
            None => {
                bytes.push(b);
                left = after;
            }
        }
    }
    let path = String::from_utf8(bytes).ok()?;
    // `/C:/x` on Windows.
    let drive = path.as_bytes().get(2) == Some(&b':') && cfg!(windows);
    Some(PathBuf::from(if drive { &path[1..] } else { &path }))
}

/// Where Node.js itself takes the types away it leaves blanks, so the places are the same, and adds
/// this at the end.
fn signature(url: &str) -> usize {
    "\n\n//# sourceURL=".len() + url.encode_utf16().count()
}

/// The source by lines: where each starts, and which can run.
struct Source {
    starts: Vec<usize>,
    /// For each unit of UTF-16, whether it is a blank.
    blank: Vec<bool>,
    code: Vec<bool>,
}

impl Source {
    fn new(text: &str) -> Self {
        let mut starts = vec![0];
        let mut blank = Vec::with_capacity(text.len());
        for c in text.chars() {
            blank.extend(std::iter::repeat_n(c.is_whitespace(), c.len_utf16()));
            if c == '\n' {
                starts.push(blank.len());
            }
        }
        let mut comment = false;
        let code = text
            .split('\n')
            .map(|line| runs(line.trim(), &mut comment))
            .collect();
        Self {
            starts,
            blank,
            code,
        }
    }

    fn line_of(&self, offset: usize) -> u32 {
        u32::try_from(self.starts.partition_point(|s| *s <= offset)).unwrap_or(u32::MAX)
    }
}

/// Is there something that runs in the line? Not in a comment, nor where a block ends.
fn runs(line: &str, comment: &mut bool) -> bool {
    let mut left = line;
    if *comment {
        let Some((_, after)) = left.split_once("*/") else {
            return false;
        };
        *comment = false;
        left = after.trim();
    }
    while let Some(rest) = left.strip_prefix("/*") {
        let Some((_, after)) = rest.split_once("*/") else {
            *comment = true;
            return false;
        };
        left = after.trim();
    }
    !left.starts_with("//")
        && !left.starts_with("#!")
        && left.chars().any(|c| !"{}()[];,".contains(c))
}

/// The lines of a file that can run.
pub(super) fn lines(path: &Path) -> std::io::Result<BTreeSet<u32>> {
    let bytes = std::fs::read(path)?;
    let source = Source::new(&String::from_utf8_lossy(&bytes));
    let numbered = (1..).zip(source.code);
    Ok(numbered.filter(|(_, code)| *code).map(|(n, _)| n).collect())
}

/// Adds what one process ran to what is known of each file. `wanted` says which files count, and
/// the answer is whether it ran any of them.
pub(super) fn add(
    dump: &Dump,
    wanted: &dyn Fn(&Path) -> bool,
    found: &mut BTreeMap<PathBuf, FileCover>,
) -> bool {
    let mut any = false;
    for script in &dump.result {
        let Some(path) = path_of(&script.url).and_then(|p| p.canonicalize().ok()) else {
            continue;
        };
        if !wanted(&path) {
            continue;
        }
        let Ok(bytes) = std::fs::read(&path) else {
            continue;
        };
        // Node.js takes the mark at the start away.
        let text = String::from_utf8_lossy(&bytes);
        let source = Source::new(text.trim_start_matches('\u{feff}'));
        let file = found.entry(path).or_default();
        file.loaded = true;
        any = true;
        // The places are of what V8 was given. A loader such as tsx gives it a translation.
        let whole = script.functions.iter().flat_map(|f| &f.ranges);
        let end = whole.map(|r| r.end_offset).max().unwrap_or(0);
        if end != source.blank.len() && end != source.blank.len() + signature(&script.url) {
            file.problem = Some(
                "Node.js ran a translation of it, not the file: build it first and run what is built"
                    .to_string(),
            );
            file.lines.clear();
            file.ran.clear();
            file.functions.clear();
            continue;
        }
        if file.problem.is_some() {
            continue;
        }
        // The outer ones come first, so what is inside is written over them.
        let mut ran = vec![false; source.blank.len()];
        for range in script.functions.iter().flat_map(|f| &f.ranges) {
            let end = range.end_offset.min(ran.len());
            if let Some(part) = ran.get_mut(range.start_offset..end) {
                part.fill(range.count > 0);
            }
        }
        for (i, _) in source.code.iter().enumerate().filter(|(_, code)| **code) {
            let start = source.starts[i];
            let end = source.starts.get(i + 1).copied().unwrap_or(ran.len());
            let number = u32::try_from(i + 1).unwrap_or(u32::MAX);
            file.lines.insert(number);
            if (start..end).any(|at| ran[at] && !source.blank[at]) {
                file.ran.insert(number);
            }
        }
        for f in &script.functions {
            let Some(whole) = f.ranges.first() else {
                continue;
            };
            // The one without a name that has all of the file is the file.
            if f.function_name.is_empty() && whole.start_offset == 0 {
                continue;
            }
            let (line, last) = (
                source.line_of(whole.start_offset),
                source.line_of(whole.end_offset.saturating_sub(1)),
            );
            let name = match f.function_name.as_str() {
                "" => super::NAMELESS,
                name => name,
            };
            let lines: Vec<u32> = (line..=last).filter(|l| file.lines.contains(l)).collect();
            let key = (line, name.to_string(), whole.start_offset);
            let one = file
                .functions
                .entry(key)
                .or_insert_with(|| Function { lines, ran: false });
            one.ran |= whole.count > 0;
        }
    }
    any
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_that_can_run_has_more_than_a_comment_or_a_bracket() {
        let text = "// a\nlet x = 1;\n/* b\n c */\n}\n});\n/* d */ y();\n\n} else {";
        let source = Source::new(text);
        assert_eq!(
            source.code,
            [false, true, false, false, false, false, true, false, true]
        );
        assert_eq!(source.line_of(0), 1);
        assert_eq!(source.line_of(5), 2);
    }

    #[test]
    fn an_address_is_a_path() {
        assert_eq!(path_of("file:///a%20b/%C3%B1.js"), Some("/a b/ñ.js".into()));
        assert_eq!(path_of("node:fs"), None);
    }
}
