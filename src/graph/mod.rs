//! Internal import graph: which module depends on which, so we can port leaves first.
//!
//! This is deliberately heuristic: it is good enough to order work and spot cycles, and it is not
//! a build system. An import it cannot follow is not dropped: the unit that has it is marked, because
//! "port this first" must be true or say that it may not be.

mod c;
mod cycles;
mod go;
mod index;
mod js;
mod jvm;
pub(crate) mod paths;
mod project;
mod python;
mod ruby;
#[cfg(test)]
mod tests;
mod waves;

pub use cycles::{Cut, CycleAdvice};
pub(crate) use js::strip_js_comments;
pub use jvm::JvmScope;
pub use paths::{dir_of, normalize_path, strip_ext};
pub use project::Project;
pub use python::{Names, When};
pub use ruby::RubyConstant;

use crate::lang::Lang;
use index::{Index, family};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};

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
        when: When,
    },
    /// The names that a Python file gives to who imports it, and where they come from.
    PyNames(Box<Names>),
    /// JS/TS module specifier
    Js(String),
    /// JS/TS module that only gives types: the compiler erases the import.
    JsTypes(String),
    /// An import whose target is known when the program runs, as it is written.
    Computed(String),
    /// A JS/TS file that neither imports nor exports: other scripts may give it its globals.
    ClassicScript,
    /// Go import path
    Go(String),
    /// Java/Kotlin/Scala import
    Jvm(String),
    /// What a Java/Kotlin/Scala file declares, and uses without an import.
    JvmScope(JvmScope),
    /// Ruby require_relative
    RubyRel(String),
    /// Ruby require, internal when it matches a file under `lib/`.
    RubyLib(String),
    /// The constants that a Ruby file defines and uses: most files need no `require`.
    RubyScope {
        declares: Vec<RubyConstant>,
        /// (full names of the modules and classes around it, outermost first and separated by
        /// spaces; name as it is written)
        refs: Vec<(String, String)>,
    },
}

impl RawImport {
    /// How to name the import in a message.
    fn written(&self) -> String {
        let text = match self {
            Self::Include(s)
            | Self::SysInclude(s)
            | Self::Js(s)
            | Self::JsTypes(s)
            | Self::Computed(s)
            | Self::Go(s)
            | Self::Jvm(s)
            | Self::RubyRel(s)
            | Self::RubyLib(s) => s,
            Self::Py {
                module,
                names,
                level,
                ..
            } => {
                let path = std::iter::once(module).chain(names);
                let path: Vec<&str> = path.map(String::as_str).filter(|p| !p.is_empty()).collect();
                return ".".repeat(*level) + &path.join(".");
            }
            Self::JvmScope(scope) => &scope.package,
            Self::ClassicScript => "(globals)",
            Self::RubyScope { .. } => "(constants)",
            Self::PyNames(_) => "(names)",
        };
        text.to_string()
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
        Lang::Java | Lang::Kotlin | Lang::Scala => jvm::extract(lang, rel, content, &mut out),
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
    /// How many imports lead to each of `deps`, in the same order.
    pub refs: Vec<usize>,
    /// How many internal units depend on this one.
    pub used_by: usize,
    /// 0 = leaf (depends on nothing internal). Port in ascending wave order.
    pub wave: usize,
    /// Part of a dependency cycle.
    pub tangled: bool,
    /// Units it only uses the types of: not needed at run time, but a port needs them.
    pub types: Vec<usize>,
    /// Imports of code copied from other projects, such as `vendor/`: libraries inside the tree.
    pub vendored: Vec<String>,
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

impl Unresolved {
    fn new(file: &str, import: &str, reason: &'static str) -> Self {
        Self {
            file: file.to_string(),
            import: import.to_string(),
            reason,
        }
    }
}

const NO_FILE: &str = "no file matches it";
const LEFT_OUT: &str = "left out of the plan: a test, an example, generated or ignored by git";
const OUTSIDE: &str = "outside the scanned folder";
pub(crate) const INSIDE: &str = "imported inside a function: needed to work, not to load";
const COMPUTED: &str = "known only at run time";
const GLOBALS: &str = "no import and no export: it may use what other scripts define";
const IMPLICIT: &str = "this tool brings names into scope without an import";

/// What an import leads to.
enum Target {
    Units(Vec<usize>),
    /// A library, a style sheet…: nothing to port here.
    External,
    /// Somebody else's code, copied into this repository.
    Vendored,
    /// Perhaps an internal unit, and why we cannot tell.
    Unknown(&'static str),
}

/// Folders with copies of other people's code.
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
        Target::Vendored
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
    /// What to do about each of `cycles`, in the same order.
    pub advice: Vec<CycleAdvice>,
}

/// Finds the units an import refers to.
struct Resolver<'a> {
    index: &'a Index,
    project: &'a Project,
    js: js::Resolver<'a>,
    classic_scripts: usize,
    python: python::Resolver<'a>,
    jvm: jvm::Resolver<'a>,
    ruby: ruby::Resolver<'a>,
    go: go::Resolver<'a>,
}

impl<'a> Resolver<'a> {
    fn new(files: &[GraphFile<'a>], index: &'a Index, project: &'a Project) -> Self {
        let scripts = files
            .iter()
            .filter(|f| family(f.lang) == Lang::JavaScript)
            .map(|f| f.rel);
        let go_imports = files
            .iter()
            .flat_map(|f| f.imports)
            .filter_map(|i| match i {
                RawImport::Go(path) => Some(path.as_str()),
                _ => None,
            });
        Self {
            index,
            project,
            js: js::Resolver::new(index, project, scripts),
            classic_scripts: files
                .iter()
                .filter(|f| f.imports.contains(&RawImport::ClassicScript))
                .count(),
            python: python::Resolver::new(index, project, files),
            jvm: jvm::Resolver::new(index, files),
            ruby: ruby::Resolver::new(index, project, files),
            go: go::Resolver::new(index, project, go_imports),
        }
    }

    fn target(&self, from: &str, import: &RawImport) -> Target {
        let index = self.index;
        match import {
            RawImport::Include(spec) => c::resolve(index, self.project, from, spec),
            RawImport::SysInclude(spec) => c::resolve_angle(index, from, spec),
            RawImport::Py {
                module,
                names,
                level,
                ..
            } => self.python.resolve(from, module, names, *level),
            RawImport::PyNames(_) => Target::External,
            RawImport::Js(spec) | RawImport::JsTypes(spec) => self.js.resolve(from, spec),
            RawImport::Computed(_) => Target::Unknown(COMPUTED),
            // One script alone has nobody to share globals with.
            RawImport::ClassicScript if self.classic_scripts > 1 => Target::Unknown(GLOBALS),
            RawImport::ClassicScript => Target::External,
            RawImport::Go(path) => self.go.resolve(from, path),
            RawImport::Jvm(path) => self.jvm.import(from, path),
            RawImport::JvmScope(scope) => Target::Units(self.jvm.scope(from, scope)),
            RawImport::RubyRel(spec) => self.ruby.relative(from, spec),
            RawImport::RubyLib(spec) => self.ruby.required(from, spec),
            RawImport::RubyScope { refs, .. } => Target::Units(self.ruby.constants(from, refs)),
        }
    }
}

/// What the imports of one unit lead to.
#[derive(Default, Clone)]
struct Links {
    deps: BTreeSet<usize>,
    /// Imports that lead to each unit in `deps`.
    refs: BTreeMap<usize, usize>,
    types: BTreeSet<usize>,
    vendored: BTreeSet<String>,
    unresolved: BTreeSet<Unresolved>,
    /// Imports inside functions, and the units they lead to.
    later: Vec<(Unresolved, Vec<usize>)>,
}

impl Links {
    fn add(&mut self, file: &str, import: &RawImport, target: Target) {
        let only_types = matches!(
            import,
            RawImport::JsTypes(_)
                | RawImport::Py {
                    when: When::Never,
                    ..
                }
        );
        let later = matches!(
            import,
            RawImport::Py {
                when: When::Later,
                ..
            }
        );
        match target {
            Target::Units(units) if later => {
                self.later
                    .push((Unresolved::new(file, &import.written(), INSIDE), units));
            }
            Target::Units(units) if only_types => self.types.extend(units),
            Target::Units(units) => {
                for &u in &units {
                    *self.refs.entry(u).or_default() += 1;
                }
                self.deps.extend(units);
            }
            Target::Unknown(reason) if !only_types => {
                self.doubt(file, &import.written(), reason);
            }
            Target::Vendored if !only_types => {
                self.vendored.insert(import.written());
            }
            Target::Unknown(_) | Target::Vendored | Target::External => {}
        }
    }

    fn doubt(&mut self, file: &str, import: &str, reason: &'static str) {
        self.unresolved
            .insert(Unresolved::new(file, import, reason));
    }

    /// What is left to tell once every import of the unit is known.
    fn settle(&mut self, unit: usize) {
        self.deps.remove(&unit);
        self.types.remove(&unit);
        self.types.retain(|t| !self.deps.contains(t));
        for (import, units) in std::mem::take(&mut self.later) {
            // The module also needs it to load: no news.
            if !units.iter().all(|u| *u == unit || self.deps.contains(u)) {
                self.unresolved.insert(import);
            }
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
        if family(f.lang) == Lang::JavaScript
            && let Some(tool) = resolver.js.implicit(f.rel)
        {
            links[unit].doubt(f.rel, tool, IMPLICIT);
        }
    }

    // The rest of a Go package may be left out, and it is still part of the package.
    for (rel, imports) in &project.generated {
        if let Some(unit) = index.unit(Lang::Go, &go::unit_id(rel)) {
            for import in imports {
                links[unit].add(rel, import, resolver.target(rel, import));
            }
        }
    }

    let mut units = index.units;
    let mut used_by = vec![0usize; units.len()];
    for (i, (unit, mut links)) in units.iter_mut().zip(links).enumerate() {
        links.settle(i);
        unit.types = links.types.into_iter().collect();
        unit.refs = links
            .deps
            .iter()
            .map(|d| links.refs.get(d).copied().unwrap_or(1))
            .collect();
        unit.deps = links.deps.into_iter().collect();
        unit.vendored = links.vendored.into_iter().collect();
        unit.unresolved = links.unresolved.into_iter().collect();
        for &d in &unit.deps {
            used_by[d] += 1;
        }
    }
    for (u, n) in units.iter_mut().zip(used_by) {
        u.used_by = n;
        if n > 0 {
            // Somebody imports it, so it is a module after all.
            u.unresolved.retain(|i| i.reason != GLOBALS);
        }
    }
    let cycles = waves::assign(&mut units);
    let advice = cycles::advise(&units, &cycles);
    Graph {
        units,
        cycles,
        advice,
    }
}
