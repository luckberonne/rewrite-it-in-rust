//! Whether two runs left the same files.
//!
//! Compared: which files and directories there are, what kind each one is, its contents, the
//! target of a symbolic link and the permissions. Not compared: dates and owners. What can't be
//! read is a difference, never a file to skip.

use super::compare::difference;
use super::compare_as::file_output;
use super::exec::MAX_OUTPUT;
use super::files::FileRules;
use super::tree::{Entry, Kind, Name, Tree, show_path};
use super::{DiffOptions, FirstDiff};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;

/// How a file differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum FileProblem {
    /// Only the original wrote it.
    Missing,
    /// Only the port wrote it.
    Extra,
    /// A file in one, a directory or a link in the other.
    Kind,
    Content,
    /// Symbolic links to different places.
    Target,
    Permissions,
    Unreadable,
}

#[derive(Debug, Clone, Serialize)]
pub struct FileDiff {
    /// `{out}/…`, a path from where the commands run, or `{}` for the input edited in place.
    pub path: String,
    pub problem: FileProblem,
    /// The difference in words.
    pub text: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_diff: Option<FirstDiff>,
}

/// The comparison of what two runs wrote.
pub(crate) struct Written<'a> {
    old: &'a Tree,
    new: &'a Tree,
    pub(crate) diffs: Vec<FileDiff>,
    /// Files, links and the like. Directories are compared, not counted.
    pub(crate) compared: usize,
    pub(crate) ignored: usize,
    /// The rules of [`FileRules::names`] that hide a difference.
    pub(crate) needs: BTreeSet<usize>,
    /// Files with the same text only under the rules of the contract.
    loose: Vec<&'a Name>,
    /// Files that are identical.
    same: Vec<&'a Name>,
}

/// What comparing one name found.
#[derive(Default)]
struct Found {
    diffs: Vec<FileDiff>,
    needs: BTreeSet<usize>,
    /// For two files with the same contents: whether that took the rules.
    loose: Option<bool>,
}

/// Compare two trees. `sides` names them in the messages.
pub(super) fn compare<'a>(
    old: &'a Tree,
    new: &'a Tree,
    sides: [&str; 2],
    opts: &DiffOptions,
) -> Written<'a> {
    let rules = &opts.files;
    let mut w = Written::nothing(old, new);
    for (side, tree) in sides.iter().zip([old, new]) {
        for (name, error) in &tree.errors {
            if rules.ignored(name, false).is_none() {
                let text = format!("can't be read in {side}: {error}");
                w.diffs.push(diff(name, FileProblem::Unreadable, text));
            }
        }
    }

    let mut pairs: BTreeMap<&Name, [Option<&Entry>; 2]> = BTreeMap::new();
    for (side, tree) in [old, new].into_iter().enumerate() {
        for (name, entry) in &tree.entries {
            pairs.entry(name).or_default()[side] = Some(entry);
        }
    }
    if let (Some(a), Some(b)) = (&old.input, &new.input)
        && (a.edited || b.edited)
    {
        pairs.insert(&a.name, [a.entry.as_ref(), b.entry.as_ref()]);
    }
    let judge = Judge {
        old,
        new,
        sides,
        opts,
    };
    // A directory that only one run has: what is in it is not news.
    let mut inside: Option<&Name> = None;
    for (name, pair) in pairs {
        if inside.is_some_and(|dir| name.is_in(dir)) {
            continue;
        }
        let entries = pair.iter().flatten().count();
        let dirs = pair
            .iter()
            .flatten()
            .filter(|e| e.kind == Kind::Dir)
            .count();
        let only_dirs = dirs == entries;
        let found = judge.pair(name, pair);
        if let Some(rule) = rules.ignored(name, only_dirs) {
            w.ignored += usize::from(!only_dirs);
            if !found.diffs.is_empty() {
                w.needs.insert(rule);
            }
            continue;
        }
        w.compared += usize::from(!only_dirs);
        if dirs == 1 {
            inside = Some(name);
        }
        w.diffs.extend(found.diffs);
        w.needs.extend(found.needs);
        match found.loose {
            Some(true) => w.loose.push(name),
            Some(false) => w.same.push(name),
            None => {}
        }
    }
    w
}

fn diff(name: &Name, problem: FileProblem, text: String) -> FileDiff {
    let text = match name {
        Name::Input(_) => format!("(the input, edited in place) {text}"),
        _ => text,
    };
    FileDiff {
        path: name.show(),
        problem,
        text,
        first_diff: None,
    }
}

enum Contents {
    Same,
    /// Only under the rules of the contract.
    Loose,
    Different(String, Option<FirstDiff>),
}

struct Judge<'a> {
    old: &'a Tree,
    new: &'a Tree,
    sides: [&'a str; 2],
    opts: &'a DiffOptions,
}

impl Judge<'_> {
    /// Compare what the two runs have under one name.
    fn pair(&self, name: &Name, pair: [Option<&Entry>; 2]) -> Found {
        let [x, y] = self.sides;
        let mut found = Found::default();
        let mut add = |problem, text| found.diffs.push(diff(name, problem, text));
        let (a, b) = match pair {
            [Some(a), Some(b)] => (a, b),
            [Some(a), None] => {
                add(
                    FileProblem::Missing,
                    format!("is missing in {y} ({} in {x})", a.kind.name()),
                );
                return found;
            }
            [None, Some(b)] => {
                add(
                    FileProblem::Extra,
                    format!("is only in {y} ({})", b.kind.name()),
                );
                return found;
            }
            [None, None] => return found,
        };
        match (&a.kind, &b.kind) {
            (Kind::File, Kind::File) => found = self.contents(name, a, b),
            (Kind::Link(p), Kind::Link(q)) => {
                if p != q {
                    let text = format!(
                        "points to `{}` in {x}, `{}` in {y}",
                        show_path(p),
                        show_path(q)
                    );
                    add(FileProblem::Target, text);
                }
                // The permissions of a link mean nothing.
                return found;
            }
            (p, q) if p == q => {}
            (p, q) => {
                add(
                    FileProblem::Kind,
                    format!("is {} in {x}, {} in {y}", p.name(), q.name()),
                );
                return found;
            }
        }
        if a.mode != b.mode {
            if self.opts.files.ignore_permissions {
                found.needs.insert(self.opts.files.permissions_rule());
            } else {
                let text = format!("has permissions {:o} in {x}, {:o} in {y}", a.mode, b.mode);
                found.diffs.push(diff(name, FileProblem::Permissions, text));
            }
        }
        found
    }

    /// Compare two files byte for byte and, when they are text, under the rules of the contract.
    fn contents(&self, name: &Name, a: &Entry, b: &Entry) -> Found {
        let mut found = Found::default();
        match self.judge_contents(name, a, b, &mut found.needs) {
            Ok(Contents::Same) => found.loose = Some(false),
            Ok(Contents::Loose) => found.loose = Some(true),
            Ok(Contents::Different(text, first_diff)) => found.diffs.push(FileDiff {
                first_diff,
                ..diff(name, FileProblem::Content, text)
            }),
            Err((side, e)) => {
                let text = format!("can't be read in {}: {e}", self.sides[side]);
                found.diffs.push(diff(name, FileProblem::Unreadable, text));
            }
        }
        found
    }

    /// The error says which side can't be read.
    fn judge_contents(
        &self,
        name: &Name,
        a: &Entry,
        b: &Entry,
        needs: &mut BTreeSet<usize>,
    ) -> Result<Contents, (usize, io::Error)> {
        let [x, y] = self.sides;
        let Some(Spot {
            offset,
            line,
            sizes: [len_a, len_b],
        }) = first_byte(&a.at, &b.at)?
        else {
            return Ok(Contents::Same);
        };
        if len_a.max(len_b) > MAX_OUTPUT as u64 {
            let text = format!(
                "differs at offset {offset}, line {line} ({len_a} bytes in {x}, {len_b} in {y}; files over \
                 {} MiB are compared byte for byte, without the rules of the contract)",
                MAX_OUTPUT >> 20
            );
            return Ok(Contents::Different(text, None));
        }
        let old = std::fs::read(&a.at).map_err(|e| (0, e))?;
        let new = std::fs::read(&b.at).map_err(|e| (1, e))?;
        if !is_text(&old) || !is_text(&new) {
            let text = format!(
                "differs at offset {offset}: `{}` in {x}, `{}` in {y} (binary, {len_a} and {len_b} bytes)",
                hex(&old, offset),
                hex(&new, offset)
            );
            return Ok(Contents::Different(text, None));
        }
        let (mut seen_old, mut seen_new) = (BTreeSet::new(), BTreeSet::new());
        let old = self.old.spelling.apply(&old, &mut seen_old);
        let new = self.new.spelling.apply(&new, &mut seen_new);
        let spelling = &self.old.spelling;
        let same_form = spelling.same_form(&self.new.spelling, [&seen_old, &seen_new]);
        // The runs were in different directories, and that is all.
        if same_form && old == new {
            return Ok(Contents::Same);
        }
        let output = file_output(&name.show());
        if let Some(d) = difference(&output, &old, &new, self.opts) {
            return Ok(Contents::Different(d.differs(), Some(d)));
        }
        if !same_form {
            needs.insert(self.opts.files.spelling_rule());
        }
        Ok(Contents::Loose)
    }
}

impl<'a> Written<'a> {
    /// Before comparing anything.
    pub(super) fn nothing(old: &'a Tree, new: &'a Tree) -> Self {
        Written {
            old,
            new,
            diffs: Vec::new(),
            compared: 0,
            ignored: 0,
            needs: BTreeSet::new(),
            loose: Vec::new(),
            same: Vec::new(),
        }
    }

    /// The outputs are the same byte for byte, and no rule was needed for that.
    pub(crate) fn exact(&self) -> bool {
        self.loose.is_empty() && self.needs.is_empty()
    }

    /// The text files that matched only thanks to the rules: path, old and new contents.
    pub(crate) fn loose_texts(&self) -> impl Iterator<Item = (String, Vec<u8>, Vec<u8>)> {
        self.loose.iter().filter_map(|name| self.texts(name))
    }

    /// Up to `count` of the files that matched and are text of at most `max` bytes, from all over
    /// the tree.
    pub(crate) fn sample_texts(
        &self,
        count: usize,
        max: u64,
    ) -> impl Iterator<Item = (String, Vec<u8>, Vec<u8>)> {
        let all: Vec<&Name> = self
            .loose
            .iter()
            .chain(&self.same)
            .copied()
            .filter(|name| {
                let size = |tree: &Tree| {
                    let at = &tree.get(name)?.at;
                    Some(std::fs::metadata(at).ok()?.len())
                };
                size(self.old).is_some_and(|n| n > 0 && n <= max)
                    && size(self.new).is_some_and(|n| n <= max)
            })
            .collect();
        let n = all.len().min(count);
        (0..n)
            .map(move |i| all[i * all.len() / n])
            .filter_map(|name| self.texts(name))
    }

    pub(super) fn texts(&self, name: &Name) -> Option<(String, Vec<u8>, Vec<u8>)> {
        let read = |tree: &Tree| text(tree, tree.get(name)?);
        Some((name.show(), read(self.old)?, read(self.new)?))
    }

    /// Every text the programs wrote, one at a time, as `replace` patterns see it: which program
    /// did, the file and what is in it.
    pub(super) fn each_text(&self, mut see: impl FnMut(&str, &Name, &[u8])) {
        for (who, tree) in [("old", self.old), ("new", self.new)] {
            let input = tree.input.as_ref().filter(|after| after.edited);
            let edited = input.and_then(|after| Some((&after.name, after.entry.as_ref()?)));
            for (name, entry) in tree.entries.iter().chain(edited) {
                if let Some(text) = text(tree, entry) {
                    see(who, name, &text);
                }
            }
        }
    }

    /// A file that nobody could read was not compared.
    pub(super) fn unreadable(&self) -> bool {
        self.diffs
            .iter()
            .any(|d| d.problem == FileProblem::Unreadable)
    }

    /// The names in both trees, by the path that reports show.
    pub(super) fn names(&self) -> BTreeMap<String, &'a Name> {
        [self.old, self.new]
            .into_iter()
            .flat_map(|tree| {
                let input = tree.input.as_ref().map(|after| &after.name);
                tree.entries.keys().chain(input)
            })
            .map(|name| (name.show(), name))
            .collect()
    }

    /// What each program has under a name.
    pub(super) fn sides(&self, name: &Name) -> [Option<&'a Entry>; 2] {
        [self.old.get(name), self.new.get(name)]
    }
}

/// The text of a file as the comparison reads it. `None` for anything else, and for files that are
/// too large for the rules of the contract.
fn text(tree: &Tree, entry: &Entry) -> Option<Vec<u8>> {
    let small = std::fs::metadata(&entry.at).is_ok_and(|m| m.len() <= MAX_OUTPUT as u64);
    if entry.kind != Kind::File || !small {
        return None;
    }
    let data = std::fs::read(&entry.at).ok()?;
    is_text(&data).then(|| {
        tree.spelling
            .apply(&data, &mut BTreeSet::new())
            .into_owned()
    })
}

/// Where two files stop being the same.
struct Spot {
    offset: u64,
    /// Lines before it, plus one.
    line: u64,
    sizes: [u64; 2],
}

/// The first byte that differs, reading both files in pieces. The error says which side failed.
fn first_byte(a: &Path, b: &Path) -> Result<Option<Spot>, (usize, io::Error)> {
    let open = |side: usize, path: &Path| File::open(path).map_err(|e| (side, e));
    let (mut a, mut b) = (open(0, a)?, open(1, b)?);
    let size = |side: usize, f: &File| f.metadata().map(|m| m.len()).map_err(|e| (side, e));
    let sizes = [size(0, &a)?, size(1, &b)?];
    let (mut x, mut y) = (vec![0u8; PIECE], vec![0u8; PIECE]);
    let (mut offset, mut line) = (0u64, 1u64);
    let lines = |part: &[u8]| part.iter().filter(|c| **c == b'\n').count() as u64;
    loop {
        let n = fill(&mut a, &mut x).map_err(|e| (0, e))?;
        let m = fill(&mut b, &mut y).map_err(|e| (1, e))?;
        let equal = x[..n]
            .iter()
            .zip(&y[..m])
            .take_while(|(p, q)| p == q)
            .count();
        line += lines(&x[..equal]);
        offset += equal as u64;
        if equal < n || equal < m {
            return Ok(Some(Spot {
                offset,
                line,
                sizes,
            }));
        }
        if n < PIECE {
            return Ok(None);
        }
    }
}

const PIECE: usize = 64 * 1024;

/// Read until `buf` is full or the file ends.
fn fill(from: &mut impl Read, buf: &mut [u8]) -> io::Result<usize> {
    let mut n = 0;
    while n < buf.len() {
        match from.read(&mut buf[n..]) {
            Ok(0) => break,
            Ok(more) => n += more,
            Err(e) if e.kind() == io::ErrorKind::Interrupted => {}
            Err(e) => return Err(e),
        }
    }
    Ok(n)
}

/// Text in any encoding that keeps ASCII: no control characters besides the ones text uses.
/// The rules of the contract are for text; anything else has to be identical.
pub(super) fn is_text(data: &[u8]) -> bool {
    data.iter()
        .all(|b| !matches!(b, 0..=6 | 0x0e..=0x1a | 0x1c..=0x1f | 0x7f))
}

/// A few bytes from `offset` on.
fn hex(data: &[u8], offset: u64) -> String {
    let from = usize::try_from(offset).unwrap_or(usize::MAX);
    let bytes: Vec<String> = data
        .get(from..)
        .unwrap_or_default()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect();
    if bytes.is_empty() {
        "<end of file>".to_string()
    } else {
        bytes.join(" ")
    }
}

/// Nothing a reader could compare: no files, or only blank ones. A shell redirection creates its
/// file even when the program fails, so an empty file proves as much as an empty stdout.
pub(super) fn is_blank(tree: &Tree, rules: &FileRules) -> bool {
    let edited = tree
        .input
        .as_ref()
        .is_some_and(|after| after.edited && rules.ignored(&after.name, false).is_none());
    !edited
        && tree
            .entries
            .iter()
            .filter(|(name, entry)| rules.ignored(name, entry.kind == Kind::Dir).is_none())
            .all(|(_, entry)| match entry.kind {
                Kind::Dir => true,
                Kind::File => blank_file(&entry.at).unwrap_or(false),
                Kind::Link(_) | Kind::Special(_) => false,
            })
}

fn blank_file(path: &Path) -> io::Result<bool> {
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; PIECE];
    loop {
        let n = fill(&mut file, &mut buf)?;
        if !buf[..n].trim_ascii().is_empty() {
            return Ok(false);
        }
        if n < PIECE {
            return Ok(true);
        }
    }
}
