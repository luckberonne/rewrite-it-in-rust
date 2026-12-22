//! Internal import graph: which module depends on which, so we can port leaves first.
//!
//! This is deliberately heuristic (regexes, not parsers). It is good enough to
//! order work and spot cycles; it is not a build system.

mod c;
mod go;
mod js;
mod jvm;
mod paths;
mod project;
mod python;
mod ruby;
#[cfg(test)]
mod tests;
mod waves;

pub(crate) use js::strip_js_comments;
pub use paths::{dir_of, normalize_path, strip_ext};
pub use project::Project;

use crate::lang::Lang;
use paths::{common_prefix_len, file_name};
use serde::Serialize;
use std::collections::{BTreeSet, HashMap, HashSet};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RawImport {
    /// `#include "x.h"` (project header)
    Include(String),
    /// `#include <x.h>` (system/third-party header)
    SysInclude(String),
    /// Python import. `level` = number of leading dots.
    Py {
        module: String,
        names: Vec<String>,
        level: usize,
    },
    /// JS/TS module specifier
    Js(String),
    /// JS/TS module that only gives types: the compiler erases the import.
    JsTypes(String),
    /// An import whose target is known when the program runs, as it is written.
    Computed(String),
    /// Go import path
    Go(String),
    /// Java/Kotlin/Scala import
    Jvm(String),
    /// What a Java/Kotlin/Scala file needs to link names it never imports one by
    /// one: its own package and wildcard imports.
    JvmScope {
        package: String,
        wildcards: Vec<String>,
        /// Top-level types declared here.
        declares: Vec<String>,
        /// Capitalised, unqualified names mentioned in the code.
        refs: Vec<String>,
    },
    /// Ruby require_relative
    RubyRel(String),
    /// Ruby require, internal when it matches a file under `lib/`.
    RubyLib(String),
}

impl RawImport {
    /// How to name the import in a message.
    fn written(&self) -> &str {
        match self {
            Self::Include(s)
            | Self::SysInclude(s)
            | Self::Js(s)
            | Self::JsTypes(s)
            | Self::Computed(s)
            | Self::Go(s)
            | Self::Jvm(s)
            | Self::RubyRel(s)
            | Self::RubyLib(s) => s,
            Self::Py { module, .. } => module,
            Self::JvmScope { package, .. } => package,
        }
    }
}

/// `text` without line breaks, and cut at `max` characters.
fn one_line(text: &str, max: usize) -> String {
    let mut out = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if let Some((cut, _)) = out.char_indices().nth(max) {
        out.truncate(cut);
        out.push('…');
    }
    out
}

/// Pull import statements out of the source file `rel`.
pub fn extract_imports(lang: Lang, rel: &str, content: &str) -> Vec<RawImport> {
    let mut out = Vec::new();
    match lang {
        Lang::C | Lang::Cpp | Lang::ObjectiveC => c::extract(content, &mut out),
        Lang::Python => python::extract(content, &mut out),
        Lang::JavaScript | Lang::TypeScript => js::extract(rel, content, &mut out),
        Lang::Go => go::extract(content, &mut out),
        Lang::Java | Lang::Kotlin | Lang::Scala => jvm::extract(content, &mut out),
        Lang::Ruby => ruby::extract(content, &mut out),
        _ => {}
    }
    out
}

/// A source file that takes part in the graph.
pub struct GraphFile<'a> {
    pub rel: &'a str,
    pub lang: Lang,
    pub code: usize,
    pub imports: &'a [RawImport],
}

#[derive(Debug, Clone)]
pub struct UnitNode {
    /// Stable id, e.g. `src/parser` (files `src/parser.c` + `src/parser.h`).
    pub id: String,
    pub lang: Lang,
    pub files: Vec<String>,
    pub code: usize,
    /// Internal units this one depends on.
    pub deps: Vec<usize>,
    /// How many internal units depend on this one.
    pub used_by: usize,
    /// 0 = leaf (depends on nothing internal). Port in ascending wave order.
    pub wave: usize,
    /// Part of a dependency cycle.
    pub tangled: bool,
    /// Units it only uses the types of: not needed at run time, but a port needs them.
    pub types: Vec<usize>,
    /// Imports that may lead to internal units missing from `deps`.
    pub unresolved: Vec<Unresolved>,
    /// Nothing is unresolved here nor in the units below, so `wave` is right.
    pub certain: bool,
}

/// An import that nobody can follow by reading the code.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Unresolved {
    pub file: String,
    /// The import as it is written.
    pub import: String,
    pub reason: &'static str,
}

const NO_FILE: &str = "no file matches it";
const LEFT_OUT: &str = "left out of the plan: a test, an example, generated or ignored by git";
const OUTSIDE: &str = "outside the scanned folder";
const COMPUTED: &str = "known only at run time";

/// What an import leads to.
enum Target {
    Units(Vec<usize>),
    /// A library, a style sheet…: nothing to port here.
    External,
    /// Perhaps an internal unit, and why we cannot tell.
    Unknown(&'static str),
}

/// Folders with copies of other people's code: a library like any other.
const VENDORED: [&str; 9] = [
    "node_modules",
    "vendor",
    "third_party",
    "third-party",
    "thirdparty",
    "external",
    "bower_components",
    "site-packages",
    "Pods",
];

/// An import of `rel`, a source file that exists and is not in the graph.
fn left_out(rel: &str) -> Target {
    if dir_of(rel).split('/').any(|dir| VENDORED.contains(&dir)) {
        Target::External
    } else {
        Target::Unknown(LEFT_OUT)
    }
}

impl From<Option<usize>> for Target {
    fn from(unit: Option<usize>) -> Self {
        unit.map_or(Self::External, |u| Self::Units(vec![u]))
    }
}

pub struct Graph {
    pub units: Vec<UnitNode>,
    /// Groups of unit indices that form cycles (size > 1).
    pub cycles: Vec<Vec<usize>>,
}

/// Languages whose files with the same stem belong to one unit.
fn family(lang: Lang) -> Lang {
    match lang {
        Lang::C | Lang::Cpp | Lang::ObjectiveC => Lang::C,
        Lang::JavaScript | Lang::TypeScript => Lang::JavaScript,
        other => other,
    }
}

/// Every unit, and how to find one by name or by one of its files.
struct Index {
    units: Vec<UnitNode>,
    /// The name of each unit before telling apart those that share it.
    base_ids: Vec<String>,
    by_name: HashMap<(Lang, String), usize>,
    by_file: HashMap<String, usize>,
    /// File name -> full paths, sorted.
    by_file_name: HashMap<String, Vec<String>>,
}

impl Index {
    fn new(files: &[GraphFile]) -> Self {
        let sources = c::Sources::new(files);
        let mut index = Self {
            units: Vec::new(),
            base_ids: Vec::new(),
            by_name: HashMap::new(),
            by_file: HashMap::new(),
            by_file_name: HashMap::new(),
        };
        let mut taken: HashSet<String> = HashSet::new();
        for f in files {
            let id = match family(f.lang) {
                Lang::Go => go::unit_id(f.rel),
                Lang::C => sources.unit_id(f.rel),
                _ => strip_ext(f.rel).to_string(),
            };
            index.add(f, id, &mut taken);
        }
        for names in index.by_file_name.values_mut() {
            names.sort();
        }
        index
    }

    /// `src/foo.c` and `src/foo.h` are one unit; `src/foo.py` next to `src/foo.js` are two.
    fn add(&mut self, f: &GraphFile, id: String, taken: &mut HashSet<String>) {
        let next = self.units.len();
        let unit = *self
            .by_name
            .entry((family(f.lang), id.clone()))
            .or_insert(next);
        if unit == next {
            // Another language already has this name: keep the extension to tell them apart.
            let shown = if taken.insert(id.clone()) {
                id.clone()
            } else {
                f.rel.to_string()
            };
            taken.insert(shown.clone());
            self.base_ids.push(id);
            self.units.push(UnitNode {
                id: shown,
                lang: f.lang,
                files: Vec::new(),
                code: 0,
                deps: Vec::new(),
                used_by: 0,
                wave: 0,
                tangled: false,
                types: Vec::new(),
                unresolved: Vec::new(),
                certain: true,
            });
        }
        self.units[unit].files.push(f.rel.to_string());
        self.units[unit].code += f.code;
        self.by_file.insert(f.rel.to_string(), unit);
        self.by_file_name
            .entry(file_name(f.rel).to_string())
            .or_default()
            .push(f.rel.to_string());
    }

    fn unit(&self, lang: Lang, id: &str) -> Option<usize> {
        self.by_name.get(&(family(lang), id.to_string())).copied()
    }

    fn file(&self, rel: &str) -> Option<usize> {
        self.by_file.get(rel).copied()
    }

    fn files_named(&self, name: &str) -> &[String] {
        self.by_file_name.get(name).map_or(&[], Vec::as_slice)
    }

    /// The candidate that shares the longest path with `from`.
    fn closest(&self, candidates: &[usize], from: &str) -> Option<usize> {
        candidates
            .iter()
            .copied()
            .max_by_key(|&c| common_prefix_len(&self.units[c].id, from))
    }
}

/// Units by any dotted ending of their path: `src/pkg/util.py` is `util`, `pkg.util`…
struct SuffixIndex(HashMap<String, Vec<usize>>);

impl SuffixIndex {
    fn new(index: &Index, langs: &[Lang]) -> Self {
        let mut suffixes: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, u) in index.units.iter().enumerate() {
            if !langs.contains(&u.lang) {
                continue;
            }
            let dotted = index.base_ids[i].replace('/', ".");
            let dotted = dotted.strip_suffix(".__init__").unwrap_or(&dotted);
            let parts: Vec<&str> = dotted.split('.').collect();
            for start in 0..parts.len() {
                suffixes
                    .entry(parts[start..].join("."))
                    .or_default()
                    .push(i);
            }
        }
        Self(suffixes)
    }

    fn contains(&self, dotted: &str) -> bool {
        self.0.contains_key(dotted)
    }

    fn closest(&self, index: &Index, dotted: &str, from: &str) -> Option<usize> {
        index.closest(self.0.get(dotted)?, from)
    }
}

/// Finds the units an import refers to.
struct Resolver<'a> {
    index: &'a Index,
    project: &'a Project,
    js: js::Resolver<'a>,
    python: SuffixIndex,
    jvm: SuffixIndex,
    jvm_types: jvm::Types<'a>,
}

impl<'a> Resolver<'a> {
    fn new(files: &[GraphFile<'a>], index: &'a Index, project: &'a Project) -> Self {
        let scripts = files
            .iter()
            .filter(|f| family(f.lang) == Lang::JavaScript)
            .map(|f| f.rel);
        Self {
            index,
            project,
            js: js::Resolver::new(index, project, scripts),
            python: SuffixIndex::new(index, &[Lang::Python]),
            jvm: SuffixIndex::new(index, &[Lang::Java, Lang::Kotlin, Lang::Scala]),
            jvm_types: jvm::Types::new(files, index),
        }
    }

    fn target(&self, from: &str, import: &RawImport) -> Target {
        let index = self.index;
        match import {
            RawImport::Include(spec) => c::resolve(index, from, spec).into(),
            // `#include <project/header.h>` is how most C++ libraries include themselves.
            RawImport::SysInclude(spec) if spec.contains('/') => {
                c::resolve_by_suffix(index, from, spec).into()
            }
            RawImport::SysInclude(_) => Target::External,
            RawImport::Py {
                module,
                names,
                level,
            } => Target::Units(python::resolve(
                index,
                &self.python,
                from,
                (module, names, *level),
            )),
            RawImport::Js(spec) | RawImport::JsTypes(spec) => self.js.resolve(from, spec),
            RawImport::Computed(_) => Target::Unknown(COMPUTED),
            RawImport::Go(path) => go::resolve(index, &self.project.go_modules, path).into(),
            RawImport::Jvm(path) => jvm::resolve_import(index, &self.jvm, from, path).into(),
            RawImport::JvmScope {
                package,
                wildcards,
                refs,
                ..
            } => Target::Units(
                self.jvm_types
                    .resolve(index, from, (package, wildcards), refs),
            ),
            RawImport::RubyRel(spec) => ruby::resolve_relative(index, from, spec).into(),
            RawImport::RubyLib(spec) => ruby::resolve_lib(index, spec).into(),
        }
    }
}

/// What the imports of one unit lead to.
#[derive(Default, Clone)]
struct Links {
    deps: BTreeSet<usize>,
    types: BTreeSet<usize>,
    unresolved: BTreeSet<Unresolved>,
}

impl Links {
    fn add(&mut self, file: &str, import: &RawImport, target: Target) {
        let only_types = matches!(import, RawImport::JsTypes(_));
        match target {
            Target::Units(units) if only_types => self.types.extend(units),
            Target::Units(units) => self.deps.extend(units),
            Target::Unknown(reason) if !only_types => {
                self.unresolved.insert(Unresolved {
                    file: file.to_string(),
                    import: import.written().to_string(),
                    reason,
                });
            }
            Target::Unknown(_) | Target::External => {}
        }
    }
}

/// Build the unit graph.
pub fn build(files: &[GraphFile], project: &Project) -> Graph {
    let index = Index::new(files);
    let resolver = Resolver::new(files, &index, project);
    let mut links = vec![Links::default(); index.units.len()];
    for f in files {
        let Some(unit) = index.file(f.rel) else {
            continue;
        };
        for import in f.imports {
            links[unit].add(f.rel, import, resolver.target(f.rel, import));
        }
    }

    let mut units = index.units;
    let mut used_by = vec![0usize; units.len()];
    for (i, (unit, mut links)) in units.iter_mut().zip(links).enumerate() {
        links.deps.remove(&i);
        links.types.remove(&i);
        unit.types = links.types.difference(&links.deps).copied().collect();
        unit.deps = links.deps.into_iter().collect();
        unit.unresolved = links.unresolved.into_iter().collect();
        for &d in &unit.deps {
            used_by[d] += 1;
        }
    }
    for (u, n) in units.iter_mut().zip(used_by) {
        u.used_by = n;
    }
    let cycles = waves::assign(&mut units);
    Graph { units, cycles }
}
