//! Writing a plan over an older one without losing what a person did to it.
//!
//! A plan file ends with a comment that lists a hash of every line and table cell the tool wrote.
//! Whatever is not in that list is the user's, and is carried into the new plan.

use super::by_hand;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

const TRAILER: &str = "<!-- riir-plan-base:";
const KEPT: &str = "## Kept from the previous plan";
const KEPT_NOTE: &str =
    "Lines of yours (or of an older plan) with no place in this one. Delete what is stale.";
pub(super) const GONE: &str = "## No longer in this plan";
const GONE_NOTE: &str =
    "Rows you ticked or edited whose module is not listed above (moved, renamed or deleted).";
const GONE_HEADER: &str = "| | Module | Files | Lines | Used by | Why |";

/// What a merge produced, for the caller to write and report.
pub struct Merged {
    pub text: String,
    /// Ticked boxes in the new plan.
    pub ticked: usize,
    /// Lines and table cells of the user's that were carried over.
    pub kept: usize,
    /// Units the old plan listed that the scan no longer finds (as code spans).
    pub gone: Vec<String>,
}

/// FNV-1a: stable across builds and platforms, which `std`'s hashers do not promise.
fn hash(text: &str) -> u32 {
    text.bytes().fold(0x811c_9dc5, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(0x0100_0193)
    })
}

/// The cells of a table row; an escaped `\|` stays inside its cell.
pub(super) fn cells(line: &str) -> Option<Vec<&str>> {
    let body = line.trim().strip_prefix('|')?;
    let mut out = Vec::new();
    let (mut start, mut escaped) = (0, false);
    for (i, c) in body.char_indices() {
        if c == '|' && !escaped {
            out.push(body[start..i].trim());
            start = i + 1;
        }
        escaped = c == '\\' && !escaped;
    }
    let rest = body[start..].trim();
    if !rest.is_empty() {
        out.push(rest);
    }
    Some(out)
}

fn row(cells: &[&str]) -> String {
    let mut line = String::from("|");
    for c in cells {
        line.push(' ');
        line.push_str(c);
        line.push_str(if c.is_empty() { "|" } else { " |" });
    }
    line
}

fn is_separator(cells: &[&str]) -> bool {
    cells
        .iter()
        .all(|c| c.contains('-') && c.chars().all(|ch| ch == '-' || ch == ':'))
}

/// A checklist item: whether it is ticked, and its text.
fn checkbox(line: &str) -> Option<(bool, &str)> {
    let item = line.trim_start();
    let item = item
        .strip_prefix("- ")
        .or_else(|| item.strip_prefix("* "))?;
    let mut rest = item.strip_prefix('[')?.chars();
    let mark = rest.next()?;
    let text = rest.as_str().strip_prefix(']')?.trim();
    Some((mark != ' ', text))
}

/// The form of a line that survives ticking it and reformatting its table.
fn normal(line: &str) -> String {
    if let Some(c) = cells(line) {
        return row(&c);
    }
    match checkbox(line) {
        Some((_, text)) => format!("- [ ] {text}"),
        None => line.trim_end().to_string(),
    }
}

/// `### Wave 0 — 3 modules` is the same section when the count changes.
fn heading(line: &str) -> Option<&str> {
    let level = line.bytes().take_while(|&b| b == b'#').count();
    (level > 0 && line[level..].starts_with(' '))
        .then(|| line.split(" — ").next().unwrap_or(line).trim_end())
}

/// What somebody wrote after a heading, which may have another count in the `new` plan.
fn added_to_heading<'a>(line: &'a str, name: &str, new: &str) -> &'a str {
    if let Some(added) = line.trim_end().strip_prefix(new) {
        return added;
    }
    let rest = line.trim_end().strip_prefix(name).unwrap_or_default();
    let count = rest.strip_prefix(" — ").and_then(|counted| {
        let after = counted.trim_start_matches(|c: char| c.is_ascii_digit() || c == ',');
        let after = after.strip_prefix(" module")?;
        let after = after.strip_prefix('s').unwrap_or(after);
        let cycles = after.strip_prefix(" (").and_then(|c| {
            c.trim_start_matches(|c: char| c.is_ascii_digit())
                .strip_prefix(" in cycles)")
        });
        Some(cycles.unwrap_or(after))
    });
    count.unwrap_or(rest)
}

fn is_unit_section(section: &str) -> bool {
    section.starts_with("### Wave ") || section == GONE || section == by_hand::SECTION
}

/// What identifies a table row within a plan. Unit rows move between waves, so no section.
fn row_key(section: &str, c: &[&str]) -> Option<String> {
    let first = c.first()?;
    if is_unit_section(section) {
        let module = c.get(1)?;
        // A person may leave the backticks out.
        let bare = first.starts_with('[') && !module.is_empty() && !module.contains('`');
        return if bare {
            Some(format!("unit `{module}`"))
        } else {
            module.starts_with('`').then(|| format!("unit {module}"))
        };
    }
    // One file can have several imports that were not followed.
    let second = if section.starts_with("### Imports")
        || section.starts_with("### Files that change together")
    {
        c.get(1).copied().unwrap_or_default()
    } else {
        ""
    };
    Some(format!("{section}\n{first}\n{second}"))
}

/// The previous file, split into its lines and the record of what the tool wrote there.
struct Old<'a> {
    lines: Vec<&'a str>,
    base: Option<HashSet<u32>>,
}

fn parse(old: &str) -> Old<'_> {
    let mut base = None;
    let mut lines = Vec::new();
    for line in old.trim_start_matches('\u{feff}').lines() {
        match line.trim().strip_prefix(TRAILER) {
            Some(list) => base.get_or_insert_with(HashSet::new).extend(
                list.split_whitespace()
                    .filter_map(|h| u32::from_str_radix(h, 16).ok()),
            ),
            None => lines.push(line),
        }
    }
    Old { lines, base }
}

/// The whole diagram, from its opening fence to its closing one. A line of it is not enough to say
/// that nobody touched it: taking an edge out leaves only lines the tool wrote.
fn diagram_key(lines: &[&str]) -> u32 {
    let text: Vec<String> = lines.iter().map(|l| normal(l)).collect();
    hash(&format!("diagram\n{}", text.join("\n")))
}

/// The diagrams in `lines`, as `(first line, last line)`.
fn diagrams(lines: &[&str]) -> Vec<(usize, usize)> {
    let mut found = Vec::new();
    let mut n = 0;
    while n < lines.len() {
        let closing = (lines[n].trim_end() == "```mermaid")
            .then(|| lines[n + 1..].iter().position(|l| l.trim() == "```"))
            .flatten();
        match closing {
            Some(len) => {
                found.push((n, n + 1 + len));
                n += len + 2;
            }
            None => n += 1,
        }
    }
    found
}

fn hashes(fresh: &str) -> BTreeSet<u32> {
    let mut set = BTreeSet::new();
    let all: Vec<&str> = fresh.lines().collect();
    for (first, last) in diagrams(&all) {
        set.insert(diagram_key(&all[first..=last]));
    }
    for line in fresh.lines().filter(|l| !l.trim().is_empty()) {
        set.insert(hash(&normal(line)));
        let row = cells(line).unwrap_or_default();
        for (i, c) in row.iter().enumerate() {
            match row.get(1) {
                Some(module) if i == 0 && *c == "[x]" => set.insert(tick_hash(module)),
                _ => set.insert(hash(c)),
            };
        }
    }
    set
}

/// `fresh` with the record that lets the next run tell the user's lines from these.
pub fn stamp(fresh: &str, text: &str) -> String {
    let list: Vec<String> = hashes(fresh).iter().map(|h| format!("{h:x}")).collect();
    format!("{}\n\n{TRAILER} {} -->\n", text.trim_end(), list.join(" "))
}

/// Is this a plan this command may update in place?
pub fn is_plan(old: &str) -> bool {
    old.trim().is_empty()
        || old.contains(TRAILER)
        || old.lines().any(|l| l.starts_with("# 🦀 RIIR plan: "))
        || old.contains("Plan generated with [rewrite-it-in-rust]")
}

/// Which of the old cells a person wrote. A plan without a record (written by an older version)
/// is compared with the new one, where counts are expected to differ.
fn is_users(old: &Old, known: &HashSet<u32>, row: &[&str], column: usize, value: &str) -> bool {
    if is_tool_tick(known, row, column, value) {
        return false;
    }
    let count = old.base.is_none()
        && column > 0
        && !value.is_empty()
        && value
            .chars()
            .all(|c| c.is_ascii_digit() || ",.%".contains(c));
    !value.is_empty() && !count && !known.contains(&hash(value))
}

/// The record of a box the tool ticked itself (its unit is ported): per module, because a bare
/// `[x]` would make every tick of the user look like the tool's.
fn tick_hash(module: &str) -> u32 {
    hash(&format!("tick {module}"))
}

/// Is this cell the `[x]` of a unit row that the tool ticked, as the old plan's record says?
fn is_tool_tick(known: &HashSet<u32>, row: &[&str], column: usize, value: &str) -> bool {
    column == 0
        && value.eq_ignore_ascii_case("[x]")
        && row.get(1).is_some_and(|m| known.contains(&tick_hash(m)))
}

fn known_hashes(old: &Old, fresh: &str) -> HashSet<u32> {
    match &old.base {
        Some(base) => base.clone(),
        None => hashes(fresh).into_iter().collect(),
    }
}

fn unit_rows<'a>(old: &'a Old) -> impl Iterator<Item = Vec<&'a str>> {
    let mut section = "";
    old.lines.iter().filter_map(move |line| {
        if let Some(h) = heading(line) {
            section = h;
        }
        let c = cells(line)?;
        (is_unit_section(section) && !is_separator(&c) && c.len() > 1 && c[1].starts_with('`'))
            .then_some(c)
    })
}

/// Modules whose row holds the user's work: they are listed even beyond `--per-wave`.
pub fn touched(old: &str, fresh: &str) -> HashSet<String> {
    let old = parse(old);
    let known = known_hashes(&old, fresh);
    unit_rows(&old)
        .filter(|c| {
            c.len() > 6
                || c.iter()
                    .enumerate()
                    .any(|(i, v)| is_users(&old, &known, c, i, v))
        })
        .map(|c| c[1].to_string())
        .collect()
}

/// Where each line of the new plan can be found by an old one.
#[derive(Default)]
struct Index<'a> {
    exact: HashMap<(String, String), usize>,
    headings: HashMap<&'a str, usize>,
    rows: HashMap<String, usize>,
    items: Vec<(&'a str, usize)>,
}

impl<'a> Index<'a> {
    fn new(lines: &[&'a str]) -> Self {
        let mut index = Self::default();
        let mut section = "";
        for (i, line) in lines.iter().enumerate() {
            if let Some(h) = heading(line) {
                section = h;
                index.headings.insert(h, i);
            }
            if line.trim().is_empty() {
                continue;
            }
            index.exact.insert((section.to_string(), normal(line)), i);
            if let Some(c) = cells(line).filter(|c| !is_separator(c)) {
                if let Some(key) = row_key(section, &c) {
                    index.rows.insert(key, i);
                }
            } else if let Some((_, text)) = checkbox(line) {
                index.items.push((text, i));
            }
        }
        index
    }

    /// The new item an old one is, possibly with a note added at its end.
    fn item(&self, text: &str) -> Option<usize> {
        // The list of first targets changes as modules are ported.
        const TARGETS: &str = "First targets: ";
        self.items
            .iter()
            .filter(|(new, _)| {
                text.starts_with(new) || (text.starts_with(TARGETS) && new.starts_with(TARGETS))
            })
            .max_by_key(|(new, _)| new.len())
            .map(|&(_, i)| i)
    }
}

/// The merge in progress: old lines are fed one by one.
struct Merger<'a> {
    old: &'a Old<'a>,
    known: HashSet<u32>,
    lines: Vec<&'a str>,
    index: Index<'a>,
    replaced: HashMap<usize, String>,
    /// The new line the next block of user text goes after.
    anchor: Option<usize>,
    block: Vec<&'a str>,
    after: BTreeMap<usize, Vec<Vec<&'a str>>>,
    homeless: Vec<Vec<&'a str>>,
    gone_rows: Vec<String>,
    kept: usize,
}

impl<'a> Merger<'a> {
    fn flush(&mut self) {
        while self.block.last().is_some_and(|l| l.trim().is_empty()) {
            self.block.pop();
        }
        if self.block.is_empty() {
            return;
        }
        let block = std::mem::take(&mut self.block);
        self.kept += block.iter().filter(|l| !l.trim().is_empty()).count();
        match self.anchor {
            Some(i) => self.after.entry(i).or_default().push(block),
            None => self.homeless.push(block),
        }
    }

    fn found(&mut self, i: usize) {
        self.flush();
        self.anchor = Some(i);
    }

    fn is_known(&self, line: &str) -> bool {
        self.known.contains(&hash(&normal(line)))
    }

    fn heading(&mut self, line: &'a str, name: &str) {
        if let Some(&i) = self.index.headings.get(name) {
            let added = added_to_heading(line, name, self.lines[i]);
            if !added.is_empty() && !self.is_known(line) {
                self.replaced.insert(i, format!("{}{added}", self.lines[i]));
                self.kept += 1;
            }
            self.found(i);
        } else if name == KEPT || name == GONE || self.is_known(line) {
            // A section that is no longer there: what follows it has no place to go back to.
            self.flush();
            self.anchor = None;
        } else {
            self.block.push(line);
        }
    }

    fn table_row(&mut self, line: &'a str, section: &str, c: &[&'a str]) {
        if is_separator(c) {
            return;
        }
        let unit = is_unit_section(section) && c.len() > 1;
        if section == GONE && row(c) == GONE_HEADER {
            return;
        }
        let key = row_key(section, c);
        let Some(&i) = key.as_ref().and_then(|k| self.index.rows.get(k)) else {
            let users = c.len() > 6
                || c.iter()
                    .enumerate()
                    .any(|(i, v)| is_users(self.old, &self.known, c, i, v));
            if unit && key.is_some() {
                if users {
                    self.gone_rows.push(row(c));
                }
            } else if users {
                self.block.push(line);
            }
            return;
        };
        let new = cells(self.lines[i]).unwrap_or_default();
        let mut merged = new.clone();
        let mut changed = 0;
        for (column, &value) in c.iter().enumerate() {
            if column >= merged.len() {
                merged.push(value);
                changed += 1;
            } else if value != new[column] && is_users(self.old, &self.known, c, column, value) {
                merged[column] = value;
                // A tick is counted as a tick, not as an edit.
                changed += usize::from(!value.eq_ignore_ascii_case("[x]"));
            }
        }
        if merged != new {
            self.kept += changed;
            let merged = row(&merged);
            self.replaced.insert(i, merged);
        }
        self.found(i);
    }

    fn item(&mut self, line: &'a str, section: &str, ticked: bool, text: &str) {
        let exact = self
            .index
            .exact
            .get(&(section.to_string(), normal(line)))
            .copied();
        let Some(i) = exact.or_else(|| self.index.item(text)) else {
            if ticked || !self.is_known(line) {
                self.block.push(line);
            }
            return;
        };
        let new = checkbox(self.lines[i]).map_or("", |(_, t)| t);
        let noted = text != new && text.starts_with(new) && !self.is_known(line);
        if ticked || noted {
            let kept_text = if noted { text } else { new };
            let mark = if ticked { 'x' } else { ' ' };
            self.replaced.insert(i, format!("- [{mark}] {kept_text}"));
            self.kept += usize::from(noted);
        }
        self.found(i);
    }

    /// If the old line `n` opens the diagram the tool wrote, untouched, the line that closes it:
    /// the new plan has its own, and a diagram somebody edited is theirs and goes the other way.
    fn tool_diagram(&mut self, n: usize, section: &str) -> Option<usize> {
        let lines = &self.old.lines;
        if lines[n].trim_end() != "```mermaid" {
            return None;
        }
        let len = lines[n + 1..].iter().position(|l| l.trim() == "```")?;
        let end = n + 1 + len;
        // Only a diagram that is exactly what the tool wrote. One with a line taken out or put in,
        // or one a person wrote, is theirs, even if every line of it is also in the tool's.
        if !self.known.contains(&diagram_key(&lines[n..=end])) {
            return None;
        }
        // Whatever follows the old diagram goes after the new one, not inside it.
        let open = self
            .index
            .exact
            .get(&(section.to_string(), "```mermaid".to_string()));
        let close = open.and_then(|&i| {
            self.lines[i..]
                .iter()
                .position(|l| l.trim() == "```")
                .map(|k| i + k)
        });
        match close {
            Some(j) => self.found(j),
            None => self.flush(),
        }
        Some(end)
    }

    fn read(&mut self) {
        let old = self.old;
        let mut section = "";
        let mut fenced = false;
        let mut skip = 0;
        for (n, &line) in old.lines.iter().enumerate() {
            if skip > n {
                continue;
            }
            if let Some(end) = self.tool_diagram(n, section) {
                skip = end + 1;
                continue;
            }
            let fence = line.trim_start().starts_with("```");
            if fenced || fence {
                // The tool writes no code blocks: everything in one is the user's.
                self.block.push(line);
                fenced ^= fence;
            } else if line.trim().is_empty() {
                if !self.block.is_empty() {
                    self.block.push(line);
                }
            } else if line == KEPT_NOTE || line == GONE_NOTE {
            } else if let Some(name) = heading(line) {
                section = name;
                self.heading(line, name);
            } else if let Some(c) = cells(line) {
                self.table_row(line, section, &c);
            } else if let Some((ticked, text)) = checkbox(line) {
                self.item(line, section, ticked, text);
            } else if let Some(&i) = self.index.exact.get(&(section.to_string(), normal(line))) {
                self.found(i);
            } else if !self.is_known(line) {
                self.block.push(line);
            }
        }
        self.flush();
    }

    fn write(mut self) -> (String, usize) {
        // Text never goes inside a table: move it below the last row.
        let mut after: BTreeMap<usize, Vec<Vec<&str>>> = BTreeMap::new();
        for (mut i, blocks) in std::mem::take(&mut self.after) {
            while self.lines[i].starts_with('|')
                && self.lines.get(i + 1).is_some_and(|l| l.starts_with('|'))
            {
                i += 1;
            }
            after.entry(i).or_default().extend(blocks);
        }
        self.widen_separators();
        let mut out: Vec<String> = Vec::new();
        for (i, line) in self.lines.iter().enumerate() {
            out.push(
                self.replaced
                    .remove(&i)
                    .unwrap_or_else(|| (*line).to_string()),
            );
            for block in after.get(&i).into_iter().flatten() {
                push_block(&mut out, block, self.lines.get(i + 1).copied());
            }
        }
        if !self.gone_rows.is_empty() {
            let mut section = vec![
                GONE,
                "",
                GONE_NOTE,
                "",
                GONE_HEADER,
                "|---|---|---|---:|---:|---|",
            ];
            section.extend(self.gone_rows.iter().map(String::as_str));
            push_block(&mut out, &section, None);
        }
        if !self.homeless.is_empty() {
            push_block(&mut out, &[KEPT, "", KEPT_NOTE], None);
            for block in &self.homeless {
                push_block(&mut out, block, None);
            }
        }
        let ticked = out.iter().filter(|l| is_ticked(l)).count();
        (out.join("\n") + "\n", ticked)
    }

    /// A column the user added to a table needs one more `---` under its header.
    fn widen_separators(&mut self) {
        let wider: Vec<(usize, usize)> = self
            .replaced
            .iter()
            .filter_map(|(&i, line)| {
                let below = cells(self.lines.get(i + 1)?)?;
                let n = cells(line)?.len();
                (is_separator(&below) && n > below.len()).then_some((i + 1, n))
            })
            .collect();
        for (i, n) in wider {
            self.replaced.insert(i, format!("{}|", "|---".repeat(n)));
        }
    }
}

fn is_ticked(line: &str) -> bool {
    match cells(line) {
        Some(c) => c.first().is_some_and(|f| f.eq_ignore_ascii_case("[x]")),
        None => checkbox(line).is_some_and(|(ticked, _)| ticked),
    }
}

/// Adds the user's block, set apart by blank lines unless it continues a list.
fn push_block(out: &mut Vec<String>, block: &[&str], next: Option<&str>) {
    let in_list = |l: &str| l.starts_with(' ') || l.starts_with("- ") || l.starts_with("* ");
    let joins = block.first().is_some_and(|l| in_list(l)) && out.last().is_some_and(|l| in_list(l));
    if !joins && out.last().is_some_and(|l| !l.is_empty()) {
        out.push(String::new());
    }
    out.extend(block.iter().map(|l| (*l).to_string()));
    let list_goes_on = joins && next.is_some_and(in_list);
    if !list_goes_on && next.is_some_and(|l| !l.is_empty()) {
        out.push(String::new());
    }
}

/// `fresh`, with the ticks, edits and notes of `old` carried into it. `units` are the modules
/// the scan found, as code spans.
pub fn merge(old: &str, fresh: &str, units: &HashSet<String>) -> Merged {
    let crlf = old.contains("\r\n");
    let old = parse(old);
    let gone = unit_rows(&old)
        .map(|c| c[1])
        .filter(|&id| !units.contains(id))
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(str::to_string)
        .collect();
    let lines: Vec<&str> = fresh.lines().collect();
    let mut merger = Merger {
        known: known_hashes(&old, fresh),
        old: &old,
        index: Index::new(&lines),
        lines,
        replaced: HashMap::new(),
        anchor: None,
        block: Vec::new(),
        after: BTreeMap::new(),
        homeless: Vec::new(),
        gone_rows: Vec::new(),
        kept: 0,
    };
    merger.read();
    let kept = merger.kept;
    let (text, ticked) = merger.write();
    let mut text = stamp(fresh, &text);
    if crlf {
        text = text.replace('\n', "\r\n");
    }
    Merged {
        text,
        ticked,
        kept,
        gone,
    }
}
