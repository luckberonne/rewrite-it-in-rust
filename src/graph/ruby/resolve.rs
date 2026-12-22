//! Which file of this repository a Ruby `require` or constant means.

use super::RubyConstant;
use crate::graph::index::Index;
use crate::graph::paths::{dir_of, resolve, strip_ext};
use crate::graph::{GraphFile, NO_FILE, OUTSIDE, Project, RawImport, Target, left_out};
use crate::lang::Lang;
use std::collections::{HashMap, HashSet};

/// Classes of Ruby and its standard library. A project that adds methods to `String` does not
/// define it.
const CORE: [&str; 125] = [
    "ArgumentError",
    "Array",
    "BasicObject",
    "BigDecimal",
    "Binding",
    "Bundler",
    "CGI",
    "CSV",
    "Class",
    "ClosedQueueError",
    "Comparable",
    "Complex",
    "Data",
    "Date",
    "DateTime",
    "Delegator",
    "Digest",
    "Dir",
    "ENV",
    "EOFError",
    "ERB",
    "Encoding",
    "EncodingError",
    "Enumerable",
    "Enumerator",
    "Errno",
    "Etc",
    "Exception",
    "FalseClass",
    "Fiber",
    "FiberError",
    "File",
    "FileUtils",
    "Float",
    "FloatDomainError",
    "Forwardable",
    "FrozenError",
    "GC",
    "Gem",
    "Hash",
    "IO",
    "IOError",
    "IndexError",
    "Integer",
    "Interrupt",
    "JSON",
    "Kernel",
    "KeyError",
    "LoadError",
    "LocalJumpError",
    "Logger",
    "Marshal",
    "MatchData",
    "Math",
    "Method",
    "Module",
    "Monitor",
    "Mutex",
    "NameError",
    "Net",
    "NilClass",
    "NoMatchingPatternError",
    "NoMemoryError",
    "NoMethodError",
    "NotImplementedError",
    "Numeric",
    "Object",
    "ObjectSpace",
    "Observable",
    "OpenSSL",
    "OpenStruct",
    "Pathname",
    "Proc",
    "Process",
    "Psych",
    "Queue",
    "Ractor",
    "Rake",
    "Random",
    "Range",
    "RangeError",
    "Rational",
    "RbConfig",
    "Regexp",
    "RegexpError",
    "Ripper",
    "Ruby",
    "RubyVM",
    "RuntimeError",
    "ScriptError",
    "SecureRandom",
    "SecurityError",
    "Set",
    "Shellwords",
    "Signal",
    "SignalException",
    "Singleton",
    "Socket",
    "StandardError",
    "StopIteration",
    "String",
    "StringIO",
    "Struct",
    "Symbol",
    "SyntaxError",
    "SystemCallError",
    "SystemExit",
    "SystemStackError",
    "TCPServer",
    "TCPSocket",
    "Tempfile",
    "Thread",
    "ThreadError",
    "Time",
    "Timeout",
    "TracePoint",
    "TrueClass",
    "TypeError",
    "URI",
    "UnboundMethod",
    "UncaughtThrowError",
    "WeakRef",
    "YAML",
    "ZeroDivisionError",
    "Zlib",
];

pub(in crate::graph) struct Resolver<'a> {
    index: &'a Index,
    project: &'a Project,
    /// What follows each `lib/` of a path, for the files under one.
    on_load_path: HashMap<&'a str, Vec<usize>>,
    /// The first folders under a `lib/`: `require "ours/x"` is ours even when there is no file.
    ours: HashSet<&'a str>,
    /// Who defines each constant, and whether it only wraps other names.
    constants: HashMap<&'a str, Vec<(usize, bool)>>,
}

impl<'a> Resolver<'a> {
    pub fn new(index: &'a Index, project: &'a Project, files: &[GraphFile<'a>]) -> Self {
        let mut on_load_path: HashMap<&str, Vec<usize>> = HashMap::new();
        let mut ours = HashSet::new();
        let mut constants: HashMap<&str, Vec<(usize, bool)>> = HashMap::new();
        for f in files.iter().filter(|f| f.lang == Lang::Ruby) {
            let Some(unit) = index.file(f.rel) else {
                continue;
            };
            let id = strip_ext(f.rel);
            let after_lib = id
                .match_indices("lib/")
                .filter(|(i, _)| *i == 0 || id[..*i].ends_with('/'))
                .map(|(i, lib)| &id[i + lib.len()..]);
            for spec in after_lib {
                on_load_path.entry(spec).or_default().push(unit);
                ours.extend(spec.split_once('/').map(|(top, _)| top));
            }
            // An initializer sets up a gem, by opening its classes if need be.
            let definitions = f
                .imports
                .iter()
                .filter(|_| !f.rel.contains("config/initializers/"));
            for import in definitions {
                if let RawImport::RubyScope { declares, .. } = import {
                    for RubyConstant { name, wraps } in declares {
                        constants.entry(name).or_default().push((unit, *wraps));
                    }
                }
            }
        }
        Self {
            index,
            project,
            on_load_path,
            ours,
            constants,
        }
    }

    pub fn relative(&self, from: &str, spec: &str) -> Target {
        match resolve(dir_of(from), spec) {
            Some(path) => self.file(&path),
            None => Target::Unknown(OUTSIDE),
        }
    }

    fn file(&self, path: &str) -> Target {
        let id = path.strip_suffix(".rb").unwrap_or(path);
        if let Some(unit) = self.index.unit(Lang::Ruby, id) {
            Target::Units(vec![unit])
        } else if self.project.exists(&format!("{id}.rb")) {
            left_out(id)
        } else {
            Target::Unknown(NO_FILE)
        }
    }

    /// `require "x/y"`, looked up in every `lib/`.
    pub fn required(&self, from: &str, spec: &str) -> Target {
        // `require "./x"` counts from where the program starts.
        if let Some(path) = spec.strip_prefix("./") {
            return self.file(path);
        }
        let spec = spec.strip_suffix(".rb").unwrap_or(spec);
        let found = self
            .on_load_path
            .get(spec)
            .and_then(|units| self.index.closest(units, from));
        match found {
            Some(unit) => Target::Units(vec![unit]),
            // A compiled extension, or a file that the build writes.
            None if spec
                .split_once('/')
                .is_some_and(|(top, _)| self.ours.contains(top)) =>
            {
                Target::Unknown(NO_FILE)
            }
            None => Target::External,
        }
    }

    /// The files that define the constants in `refs`: (where the code is, name as written).
    pub fn constants(&self, from: &str, refs: &[(String, String)]) -> Vec<usize> {
        refs.iter()
            .filter_map(|(scope, name)| self.constant(from, scope, name))
            .collect()
    }

    fn constant(&self, from: &str, scope: &str, name: &str) -> Option<usize> {
        if let Some(name) = name.strip_prefix("::") {
            return self.defined(from, name);
        }
        // Ruby looks in each scope, from the inside out. `class A::B` opens one, not two.
        let first = name.split("::").next().unwrap_or(name);
        let around = scope.rsplit(' ').find(|scope| {
            self.constants
                .contains_key(format!("{scope}::{first}").as_str())
        });
        match around {
            Some(scope) => self.defined(from, &format!("{scope}::{name}")),
            None => self.defined(from, name),
        }
    }

    /// The file that defines `name`, or the longest beginning of it that some file defines.
    fn defined(&self, from: &str, name: &str) -> Option<usize> {
        if CORE
            .binary_search(&name.split("::").next().unwrap_or(name))
            .is_ok()
        {
            return None;
        }
        let mut prefix = name;
        loop {
            if let Some(units) = self.constants.get(prefix) {
                return self.owner(from, prefix, units, prefix == name);
            }
            prefix = &prefix[..prefix.rfind("::")?];
        }
    }

    /// Of the files that open `name`, the one that is about it.
    fn owner(&self, from: &str, name: &str, units: &[(usize, bool)], whole: bool) -> Option<usize> {
        // By convention `Admin::UserRole` is in `admin/user_role.rb`, best of all under a `lib/`.
        let path = squeezed(&name.replace("::", "/"));
        let ids: Vec<(usize, bool, String)> = units
            .iter()
            .map(|&(unit, wraps)| (unit, wraps, squeezed(self.index.base_id(unit))))
            .collect();
        let pick = |fits: &dyn Fn(&str, bool) -> bool| -> Vec<usize> {
            ids.iter()
                .filter(|(_, wraps, id)| fits(id, *wraps))
                .map(|(unit, _, _)| *unit)
                .collect()
        };
        // `Gem::Missing` says nothing about `gem.rb`, when other files are in `Gem` too.
        if whole || units.len() == 1 {
            for root in ["lib/", "/", ""] {
                let end = format!("{root}{path}");
                let found = pick(&|id, _| id == end || !root.is_empty() && id.ends_with(&end));
                if !found.is_empty() {
                    return self.index.closest(&found, from);
                }
            }
        }
        let real = pick(&|_, wraps| !wraps);
        if let [unit] = real.as_slice() {
            return Some(*unit);
        }
        // Several files add to it: the one with its name.
        let last = path.rsplit('/').next().unwrap_or(&path);
        let named = pick(&|id, wraps| !wraps && id.rsplit('/').next() == Some(last));
        match named.as_slice() {
            [unit] => Some(*unit),
            _ => None,
        }
    }
}

/// `HTMLParser` and `html_parser` are the same name.
fn squeezed(path: &str) -> String {
    path.chars()
        .filter(|c| *c != '_')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

#[test]
fn the_core_classes_are_sorted() {
    assert!(CORE.is_sorted());
}
