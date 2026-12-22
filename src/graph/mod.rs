//! Internal import graph: which module depends on which, so we can port leaves first.
//!
//! This is deliberately heuristic (regexes, not parsers). It is good enough to
//! order work and spot cycles; it is not a build system.

mod c;
mod go;
mod js;
mod jvm;
mod paths;
mod python;
mod ruby;
#[cfg(test)]
mod tests;
mod waves;

pub(crate) use js::strip_js_comments;
pub use paths::{dir_of, normalize_path, strip_ext};

use crate::lang::Lang;
use paths::{common_prefix_len, file_name};
use std::collections::{HashMap, HashSet};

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

/// Pull import statements out of a source file.
pub fn extract_imports(lang: Lang, content: &str) -> Vec<RawImport> {
    let mut out = Vec::new();
    match lang {
        Lang::C | Lang::Cpp | Lang::ObjectiveC => c::extract(content, &mut out),
        Lang::Python => python::extract(content, &mut out),
        Lang::JavaScript | Lang::TypeScript => js::extract(content, &mut out),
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
    go_modules: &'a [(String, String)],
    python: SuffixIndex,
    jvm: SuffixIndex,
    jvm_types: jvm::Types<'a>,
}

impl Resolver<'_> {
    fn targets(&self, from: &str, import: &RawImport) -> Vec<usize> {
        let index = self.index;
        let one = match import {
            RawImport::Include(spec) => c::resolve(index, from, spec),
            // `#include <project/header.h>` is how most C++ libraries include themselves.
            RawImport::SysInclude(spec) if spec.contains('/') => {
                c::resolve_by_suffix(index, from, spec)
            }
            RawImport::SysInclude(_) => None,
            RawImport::Py {
                module,
                names,
                level,
            } => return python::resolve(index, &self.python, from, (module, names, *level)),
            RawImport::Js(spec) => js::resolve(index, from, spec),
            RawImport::Go(path) => go::resolve(index, self.go_modules, path),
            RawImport::Jvm(path) => jvm::resolve_import(index, &self.jvm, from, path),
            RawImport::JvmScope {
                package,
                wildcards,
                refs,
                ..
            } => {
                return self
                    .jvm_types
                    .resolve(index, from, (package, wildcards), refs);
            }
            RawImport::RubyRel(spec) => ruby::resolve_relative(index, from, spec),
            RawImport::RubyLib(spec) => ruby::resolve_lib(index, spec),
        };
        one.into_iter().collect()
    }
}

/// Build the unit graph. `go_modules` = (module path, directory) from go.mod files.
pub fn build(files: &[GraphFile], go_modules: &[(String, String)]) -> Graph {
    let index = Index::new(files);
    let resolver = Resolver {
        go_modules,
        python: SuffixIndex::new(&index, &[Lang::Python]),
        jvm: SuffixIndex::new(&index, &[Lang::Java, Lang::Kotlin, Lang::Scala]),
        jvm_types: jvm::Types::new(files, &index),
        index: &index,
    };
    let mut deps: Vec<HashSet<usize>> = vec![HashSet::new(); index.units.len()];
    for f in files {
        let Some(from) = index.file(f.rel) else {
            continue;
        };
        for import in f.imports {
            let targets = resolver.targets(f.rel, import);
            deps[from].extend(targets.into_iter().filter(|&t| t != from));
        }
    }

    let mut units = index.units;
    for (unit, deps) in units.iter_mut().zip(deps) {
        unit.deps = deps.into_iter().collect();
        unit.deps.sort_unstable();
    }
    let mut used_by = vec![0usize; units.len()];
    for &d in units.iter().flat_map(|u| &u.deps) {
        used_by[d] += 1;
    }
    for (u, n) in units.iter_mut().zip(used_by) {
        u.used_by = n;
    }
    let cycles = waves::assign(&mut units);
    Graph { units, cycles }
}
