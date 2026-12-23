//! The import graph as a Mermaid diagram, small enough for GitHub to draw.
//!
//! GitHub refuses a diagram of more than 50,000 characters and Mermaid itself stops at 500 edges, so
//! a big project is shown by directory, and past that by its busiest modules. What was left out is
//! said in the text above the diagram.

use crate::scan::Unit;
use crate::ui::thousands;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fmt::Write as _;

/// Under GitHub's 50,000, which counts the whole block.
const MAX_CHARS: usize = 40_000;
/// Under Mermaid's default of 500, and about what a person can read.
const MAX_EDGES: usize = 150;
const MAX_NODES: usize = 60;
/// A label longer than this keeps its end, where the file name is.
const LABEL_CHARS: usize = 48;

/// A node of the diagram: one module, or the modules of one directory.
struct Node {
    label: String,
    lines: usize,
    modules: usize,
    waves: (usize, usize),
}

/// Nodes and the imports between them, `(from, to)` meaning `to` imports `from`.
struct Level {
    nodes: Vec<Node>,
    edges: BTreeSet<(usize, usize)>,
    /// Whether a node is a single module, so that the waves can be drawn.
    single: bool,
}

/// What is shown, and what the text must say about it.
pub(super) struct Diagram {
    pub text: String,
    pub note: Option<String>,
}

/// Text that is safe inside a double-quoted Mermaid label, whatever the file is called.
pub(super) fn label(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let shown: &[char] = match chars.len().checked_sub(LABEL_CHARS) {
        Some(skip) if skip > 0 => &chars[skip + 1..],
        _ => &chars,
    };
    let mut out = String::new();
    if shown.len() < chars.len() {
        out.push_str("#8230;");
    }
    for &c in shown {
        match c {
            c if c.is_alphanumeric() || " /._-:+@~".contains(c) => out.push(c),
            c if c.is_control() => out.push(' '),
            c => {
                let _ = write!(out, "#{};", u32::from(c));
            }
        }
    }
    out
}

fn directory(id: &str, depth: usize) -> String {
    let parts: Vec<&str> = id.split('/').collect();
    let dirs = parts.len().saturating_sub(1);
    parts[..dirs.min(depth)].join("/")
}

fn depth_of(id: &str) -> usize {
    id.split('/').count().saturating_sub(1)
}

fn single(units: &[Unit]) -> Level {
    let index: HashMap<&str, usize> = units
        .iter()
        .enumerate()
        .map(|(i, u)| (u.id.as_str(), i))
        .collect();
    let mut edges = BTreeSet::new();
    for (to, u) in units.iter().enumerate() {
        for d in &u.depends_on {
            match index.get(d.as_str()) {
                Some(&from) if from != to => edges.insert((from, to)),
                _ => false,
            };
        }
    }
    let nodes = units
        .iter()
        .map(|u| Node {
            label: label(&u.id),
            lines: u.code,
            modules: 1,
            waves: (u.wave, u.wave),
        })
        .collect();
    Level {
        nodes,
        edges,
        single: true,
    }
}

/// The modules of every directory, cut at `depth` components, as one node each.
fn grouped(units: &[Unit], depth: usize) -> Level {
    let mut key_of: BTreeMap<String, usize> = BTreeMap::new();
    let mut nodes: Vec<Node> = Vec::new();
    let mut group = Vec::with_capacity(units.len());
    for u in units {
        let key = directory(&u.id, depth);
        let g = *key_of.entry(key.clone()).or_insert_with(|| {
            nodes.push(Node {
                label: key,
                lines: 0,
                modules: 0,
                waves: (usize::MAX, 0),
            });
            nodes.len() - 1
        });
        let n = &mut nodes[g];
        n.lines += u.code;
        n.modules += 1;
        n.waves = (n.waves.0.min(u.wave), n.waves.1.max(u.wave));
        group.push(g);
    }
    let by_id: HashMap<&str, usize> = units
        .iter()
        .enumerate()
        .map(|(i, u)| (u.id.as_str(), group[i]))
        .collect();
    let mut edges = BTreeSet::new();
    for (i, u) in units.iter().enumerate() {
        for d in &u.depends_on {
            if let Some(&from) = by_id.get(d.as_str()).filter(|&&f| f != group[i]) {
                edges.insert((from, group[i]));
            }
        }
    }
    for n in &mut nodes {
        let name = if n.label.is_empty() { "." } else { &n.label };
        n.label = format!("{}/ ({} modules)", label(name), n.modules);
    }
    Level {
        nodes,
        edges,
        single: false,
    }
}

fn node_id(i: usize) -> String {
    format!("n{i}")
}

fn render(level: &Level, keep: &[usize]) -> String {
    let at: HashMap<usize, usize> = keep.iter().enumerate().map(|(k, &i)| (i, k)).collect();
    let mut out = String::from("flowchart LR\n");
    if level.single {
        let mut waves: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for &i in keep {
            waves.entry(level.nodes[i].waves.0).or_default().push(i);
        }
        for (w, members) in &waves {
            let _ = writeln!(out, "  subgraph w{w}[\"Wave {w}\"]");
            for &i in members {
                let _ = writeln!(out, "    {}[\"{}\"]", node_id(at[&i]), level.nodes[i].label);
            }
            out.push_str("  end\n");
        }
    } else {
        for &i in keep {
            let n = &level.nodes[i];
            let _ = writeln!(
                out,
                "  {}[\"{}<br/>{} lines, waves {}-{}\"]",
                node_id(at[&i]),
                n.label,
                thousands(n.lines),
                n.waves.0,
                n.waves.1
            );
        }
    }
    for (from, to) in &level.edges {
        if let (Some(f), Some(t)) = (at.get(from), at.get(to)) {
            let _ = writeln!(out, "  {} --> {}", node_id(*f), node_id(*t));
        }
    }
    out
}

fn fits(level: &Level) -> bool {
    let all: Vec<usize> = (0..level.nodes.len()).collect();
    level.nodes.len() <= MAX_NODES
        && level.edges.len() <= MAX_EDGES
        && render(level, &all).chars().count() <= MAX_CHARS
}

/// Some nodes that are connected to each other: start at the one with most imports, then keep
/// adding the one with most imports to those already chosen, until the diagram is full.
fn busiest(level: &Level) -> Vec<usize> {
    let n = level.nodes.len();
    let mut next: Vec<Vec<usize>> = vec![Vec::new(); n];
    for &(a, b) in &level.edges {
        next[a].push(b);
        next[b].push(a);
    }
    let degree: Vec<usize> = next.iter().map(Vec::len).collect();
    let mut taken = vec![false; n];
    let mut links = vec![0usize; n];
    let mut keep = Vec::new();
    let mut edges = 0;
    while keep.len() < MAX_NODES {
        let pick = (0..n)
            .filter(|&i| !taken[i] && degree[i] > 0)
            .max_by_key(|&i| (links[i], degree[i], std::cmp::Reverse(i)));
        let Some(i) = pick else { break };
        if edges + links[i] > MAX_EDGES {
            break;
        }
        edges += links[i];
        taken[i] = true;
        keep.push(i);
        for &j in &next[i] {
            links[j] += 1;
        }
    }
    keep.sort_unstable();
    keep
}

/// The diagram of `units`, or `None` when no module imports another.
pub(super) fn diagram(units: &[Unit]) -> Option<Diagram> {
    let full = single(units);
    if full.edges.is_empty() {
        return None;
    }
    if fits(&full) {
        return Some(Diagram {
            text: render(&full, &(0..full.nodes.len()).collect::<Vec<_>>()),
            note: None,
        });
    }
    let deepest = units.iter().map(|u| depth_of(&u.id)).max().unwrap_or(0);
    let mut last = None;
    for depth in (1..=deepest).rev() {
        let level = grouped(units, depth);
        if level.edges.is_empty() {
            break;
        }
        if fits(&level) {
            let note = format!(
                "Too big to draw module by module: {} modules are shown as {} directories (cut at {} level{}), and an arrow means that some module of one imports some module of the other.",
                units.len(),
                level.nodes.len(),
                depth,
                if depth == 1 { "" } else { "s" },
            );
            let all: Vec<usize> = (0..level.nodes.len()).collect();
            return Some(Diagram {
                text: render(&level, &all),
                note: Some(note),
            });
        }
        last = Some((depth, level));
    }
    // Nothing fits whole: draw the part of the coarsest view that has most imports.
    let (level, what) = match last {
        Some((depth, level)) => (
            level,
            format!(
                "directories (cut at {depth} level{})",
                if depth == 1 { "" } else { "s" }
            ),
        ),
        None => (full, "modules".to_string()),
    };
    let keep = busiest(&level);
    let edges = level
        .edges
        .iter()
        .filter(|(a, b)| keep.contains(a) && keep.contains(b))
        .count();
    let note = format!(
        "Too big to draw whole: {} {what} are shown, from the one with most imports and then the neighbours with most links to those chosen. {} of the {} imports are among them. The tables above list the rest.",
        keep.len(),
        edges,
        level.edges.len()
    );
    Some(Diagram {
        text: render(&level, &keep),
        note: Some(note),
    })
}

/// The section of the plan, if there is anything to draw.
pub(super) fn section(md: &mut String, units: &[Unit]) {
    let Some(d) = diagram(units) else {
        return;
    };
    let _ = writeln!(md, "### Dependency graph\n");
    let _ = writeln!(
        md,
        "An arrow runs from a module to the ones that import it, so the waves read from left to right.\n"
    );
    if let Some(note) = &d.note {
        let _ = writeln!(md, "{note}\n");
    }
    let _ = writeln!(md, "```mermaid\n{}```\n", d.text);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(id: &str, wave: usize, deps: &[&str]) -> Unit {
        Unit {
            id: id.to_string(),
            language: "Python".into(),
            files: vec![id.to_string()],
            code: 10,
            depends_on: deps.iter().map(|d| d.to_string()).collect(),
            used_by: 0,
            wave,
            tangled: false,
            score: 0,
            reasons: Vec::new(),
            types_from: Vec::new(),
            vendored: Vec::new(),
            unresolved: Vec::new(),
            certain: true,
        }
    }

    /// Modules in `dirs` directories, each importing the one before it and one in the next directory.
    fn many(count: usize, dirs: usize) -> Vec<Unit> {
        (0..count)
            .map(|i| {
                let dep = [
                    format!("d{}/m{}", (i + dirs - 1) % dirs, i.saturating_sub(1)),
                    format!("d{}/m{}", i % dirs, i.saturating_sub(dirs)),
                ];
                let deps: Vec<&str> = if i == 0 {
                    Vec::new()
                } else {
                    dep.iter().map(String::as_str).collect()
                };
                unit(&format!("d{}/m{i}", i % dirs), i % 7, &deps)
            })
            .collect()
    }

    #[test]
    fn labels_have_no_character_mermaid_reads() {
        let l = label("a\"b`c#d[e](f){g}|h<i>&;%%\n\\");
        for c in [
            '"', '`', '[', ']', '(', ')', '{', '}', '|', '<', '>', '&', '%', '\n', '\\',
        ] {
            assert!(!l.contains(c), "{c:?} in {l}");
        }
        assert!(l.contains("#34;") && l.contains("#35;"));
        assert_eq!(label("日本語/ünï"), "日本語/ünï");
    }

    #[test]
    fn long_labels_keep_the_end() {
        let l = label(&format!("{}/end.py", "x".repeat(300)));
        assert!(l.starts_with("#8230;") && l.ends_with("/end.py"));
        assert!(l.chars().count() < 80);
    }

    #[test]
    fn no_imports_no_diagram() {
        assert!(diagram(&[unit("a", 0, &[]), unit("b", 0, &[])]).is_none());
    }

    #[test]
    fn small_projects_get_every_module_in_its_wave() {
        let d = diagram(&[unit("a", 0, &[]), unit("b", 1, &["a"])]).unwrap();
        assert!(d.note.is_none());
        assert!(d.text.contains("subgraph w1[\"Wave 1\"]"));
        assert!(d.text.contains("n0 --> n1"));
    }

    #[test]
    fn a_wide_project_is_collapsed_by_directory() {
        let d = diagram(&many(400, 8)).unwrap();
        assert!(
            d.note
                .unwrap()
                .contains("400 modules are shown as 8 directories")
        );
        assert!(d.text.contains("d3/ (50 modules)"));
    }

    #[test]
    fn a_huge_project_stays_under_the_limit() {
        for (count, dirs) in [(3000, 1), (3000, 400), (20_000, 2_000)] {
            let d = diagram(&many(count, dirs)).unwrap();
            assert!(d.text.chars().count() < 45_000, "{count} in {dirs}");
            assert!(d.text.matches("-->").count() <= MAX_EDGES);
            assert!(d.note.is_some());
        }
    }
}
