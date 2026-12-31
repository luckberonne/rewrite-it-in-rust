//! What an agent needs to port one unit, short enough to read every time.

use super::interface::{self, Interface};
use super::pick::Group;
use super::state::Status;
use super::traps;
use crate::graph::{RawImport, extract_imports};
use crate::lang::Lang;
use crate::scan::ScanReport;
use crate::ui::thousands;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::Path;

/// A module of more lines than this is split before it is ported.
pub const SPLIT_LINES: usize = 1000;
/// Files bigger than this are not read for the interface.
const READ_LIMIT: u64 = 2_000_000;
const USERS_SHOWN: usize = 6;

#[derive(Debug, Serialize)]
pub struct Crate {
    pub import: String,
    pub crates: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Brief {
    /// The id for `cargo riir unit` and `gate --unit`.
    pub unit: String,
    pub status: Status,
    /// More than one module: they are ported whole, as they need each other.
    pub modules: Vec<String>,
    /// The unit is the whole program (`unit pin --whole`): there is nothing to split.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub whole: bool,
    pub language: String,
    pub files: Vec<String>,
    pub lines: usize,
    /// A rough estimate: about 4 bytes a token to read; the Rust is a fifth longer.
    pub tokens_read: usize,
    pub tokens_write: usize,
    pub used_by: Vec<String>,
    pub used_by_count: usize,
    /// `None` when the language is not read.
    pub interface: Option<Vec<String>>,
    pub interface_more: usize,
    pub depends_on: Vec<String>,
    pub crates: Vec<Crate>,
    pub vendored: Vec<String>,
    /// Imports that could not be followed: the unit may need something nobody sees.
    pub unresolved: Vec<String>,
    pub certain: bool,
    pub skill: String,
    pub traps: Vec<&'static str>,
    pub split_first: bool,
    /// Units it only takes types from that are not ported yet: define their types first.
    pub define_first: Vec<String>,
    /// Others use its types: freeze them once written.
    pub shared_types: bool,
    pub then: Vec<String>,
}

/// Source files of the unit, as `(path, text)`; those too big or unreadable are left out.
fn sources(root: &Path, files: &[String]) -> Vec<(String, String)> {
    files
        .iter()
        .filter(|f| std::fs::metadata(root.join(f)).is_ok_and(|m| m.len() <= READ_LIMIT))
        .filter_map(|f| Some((f.clone(), std::fs::read_to_string(root.join(f)).ok()?)))
        .collect()
}

/// Crates for what the unit imports from outside the project, where the crate map knows them.
fn crates(lang: Lang, r: &ScanReport, files: &[(String, String)]) -> Vec<Crate> {
    let map = crate::cratemap::map();
    let internal: BTreeSet<&str> = r
        .units
        .iter()
        .flat_map(|u| &u.files)
        .flat_map(|f| crate::graph::strip_ext(f).split('/'))
        .collect();
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut add = |eco: &str, key: &str, shown: String| {
        // `typing` and the like have a row but no crate: nothing to tell.
        if let Some(e) = map.lookup(eco, key).filter(|e| !e.crates.is_empty())
            && seen.insert(shown.clone())
        {
            out.push(Crate {
                import: shown,
                crates: e.crates.clone(),
            });
        }
    };
    for (path, text) in files {
        for imp in extract_imports(lang, path, text) {
            match imp {
                RawImport::SysInclude(inc) => {
                    let keys = crate::deps::include_keys(&inc);
                    if let Some(k) = keys.iter().find(|k| map.lookup("c", k).is_some()) {
                        add("c", k, format!("#include <{inc}>"));
                    }
                }
                RawImport::Py {
                    module, level: 0, ..
                } => {
                    let top = module.split('.').next().unwrap_or(&module).to_string();
                    if !internal.contains(top.as_str()) {
                        add("python", &top, top.clone());
                    }
                }
                RawImport::Js(spec) if !spec.starts_with(['.', '/']) => {
                    add("npm", &spec, spec.clone())
                }
                RawImport::Go(p) => add("go", &p, p.clone()),
                _ => {}
            }
        }
    }
    out
}

pub fn build(
    r: &ScanReport,
    root: &Path,
    g: &Group,
    status: Status,
    done: &dyn Fn(&str) -> bool,
    then: Vec<String>,
) -> Brief {
    // None: a person wrote the unit, and nobody knows its language.
    let lang = Lang::ALL
        .into_iter()
        .find(|l| l.name() == g.members[0].language);
    let ids = g.ids();
    let files: Vec<String> = g.members.iter().flat_map(|u| u.files.clone()).collect();
    let read = sources(root, &files);
    let bytes: usize = read.iter().map(|(_, t)| t.len()).sum();
    let lines = g.code();
    let outside = |list: Vec<&String>| -> Vec<String> {
        let mut v: Vec<String> = list
            .into_iter()
            .filter(|i| !ids.contains(i))
            .cloned()
            .collect();
        v.sort();
        v.dedup();
        v
    };
    let users = outside(
        r.units
            .iter()
            .filter(|o| o.depends_on.iter().any(|d| ids.contains(d)))
            .map(|o| &o.id)
            .collect(),
    );
    let used_by_count = users.len();
    let read_names = |files| lang.and_then(|l| interface::read(l, files));
    let Interface { names, more } = read_names(&read).unwrap_or(Interface {
        names: Vec::new(),
        more: 0,
    });
    let empty = |id: &String| {
        r.units
            .iter()
            .any(|u| u.id == *id && super::pick::has_no_code(u))
    };
    let known = read_names(&[]).is_some();
    let unresolved: Vec<String> = g
        .members
        .iter()
        .flat_map(|u| &u.unresolved)
        .map(|i| format!("{} in {}", i.import, i.file))
        .collect();
    Brief {
        unit: g.lead.clone(),
        whole: false,
        status,
        modules: if ids.len() > 1 {
            ids.clone()
        } else {
            Vec::new()
        },
        language: g.members[0].language.clone(),
        files,
        lines,
        tokens_read: bytes / 4,
        tokens_write: bytes / 4 * 6 / 5,
        used_by: users.into_iter().take(USERS_SHOWN).collect(),
        used_by_count,
        interface: known.then_some(names),
        interface_more: more,
        depends_on: outside(
            g.members
                .iter()
                .flat_map(|u| &u.depends_on)
                .filter(|id| !empty(id))
                .collect(),
        ),
        crates: lang.map_or_else(Vec::new, |l| crates(l, r, &read)),
        vendored: outside(g.members.iter().flat_map(|u| &u.vendored).collect()),
        unresolved,
        certain: g.certain(),
        skill: lang
            .map_or("other-languages-to-rust", |l| l.interop().skill)
            .to_string(),
        traps: lang.map_or(traps::ANY, traps::of).to_vec(),
        split_first: lines > SPLIT_LINES,
        define_first: outside(g.members.iter().flat_map(|u| &u.types_from).collect())
            .into_iter()
            .filter(|t| !done(t))
            .collect(),
        shared_types: used_by_count >= 2,
        then,
    }
}

fn list(items: &[String], more: usize) -> String {
    let tail = if more > 0 {
        format!(", …{more} more")
    } else {
        String::new()
    };
    format!("{}{tail}", items.join(", "))
}

/// The brief as text: a screen, not a report.
pub fn render(b: &Brief) -> String {
    let mut out = String::new();
    let mut line = |s: String| {
        out.push_str(&s);
        out.push('\n');
    };
    let cycle = if b.whole {
        " (the whole program: port it as one)".to_string()
    } else if b.modules.is_empty() {
        String::new()
    } else {
        format!(" (a cycle of {}: port them whole)", b.modules.len())
    };
    line(format!("Next: {}{cycle}  [{}]", b.unit, b.status));
    if !b.modules.is_empty() {
        line(format!("  modules  {}", b.modules.join(" ↔ ")));
    }
    line(format!(
        "  files    {} ({} lines; ~{} tokens to read, ~{} to write)",
        list(
            &b.files.iter().take(8).cloned().collect::<Vec<_>>(),
            b.files.len().saturating_sub(8)
        ),
        thousands(b.lines),
        thousands(b.tokens_read),
        thousands(b.tokens_write)
    ));
    if b.split_first {
        line(format!(
            "  SPLIT    over {} lines: split it into pieces that each fit one go, then port the leaf piece first",
            thousands(SPLIT_LINES)
        ));
    }
    line(format!(
        "  used by  {}",
        if b.used_by_count == 0 {
            "nothing in the project (an entry point or unused)".to_string()
        } else {
            list(&b.used_by, b.used_by_count.saturating_sub(b.used_by.len()))
        }
    ));
    match &b.interface {
        Some(names) if names.is_empty() => {
            line("  exports  none found by a line reader: check the file".into())
        }
        Some(names) => {
            line("  exports  keep these names and signatures:".into());
            for n in names {
                line(format!("             {n}"));
            }
            if b.interface_more > 0 {
                line(format!("             …and {} more", b.interface_more));
            }
        }
        None => line(format!(
            "  exports  not read for {}: list its public names before porting",
            b.language
        )),
    }
    if !b.depends_on.is_empty() {
        line(format!(
            "  needs    {} (already ported)",
            list(&b.depends_on, 0)
        ));
    }
    for c in &b.crates {
        line(format!("  crates   {} → {}", c.import, c.crates.join(", ")));
    }
    if !b.vendored.is_empty() {
        line(format!(
            "  vendored {}: a crate, or port it too",
            list(&b.vendored, 0)
        ));
    }
    if !b.define_first.is_empty() {
        line(format!(
            "  types    define first (shared, not ported yet): {}",
            list(&b.define_first, 0)
        ));
    }
    if b.shared_types {
        line(format!(
            "  shared   {} units use it: write its types once and freeze them",
            b.used_by_count
        ));
    }
    if !b.certain {
        line(format!(
            "  CAUTION  imports not followed ({}): it may need something not listed",
            list(
                &b.unresolved.iter().take(3).cloned().collect::<Vec<_>>(),
                b.unresolved.len().saturating_sub(3)
            )
        ));
    }
    line(format!("  skill    skills/{}/SKILL.md", b.skill));
    line("  traps".into());
    for t in &b.traps {
        line(format!("    - {t}"));
    }
    if !b.then.is_empty() {
        line(format!("  after it {}", list(&b.then, 0)));
    }
    out
}
