//! Which module of this repository a Python import means.

use super::names::{Names, Source};
use super::stdlib;
use crate::cratemap;
use crate::graph::index::{Index, SuffixIndex};
use crate::graph::paths::{ancestors, common_prefix_len, dir_of, join, resolve};
use crate::graph::{GraphFile, NO_FILE, OUTSIDE, Project, RawImport, Target, left_out};
use crate::lang::Lang;
use std::collections::{HashMap, HashSet};

/// How many modules a name may be passed through: more is two that take it from each other.
const HOPS: usize = 8;

/// Folders that a build puts on `sys.path`.
const ROOTS: [&str; 4] = ["src", "lib", "python", "py"];

pub(in crate::graph) struct Resolver<'a> {
    index: &'a Index,
    project: &'a Project,
    modules: SuffixIndex,
    /// Folders with an `__init__.py`.
    packages: HashSet<&'a str>,
    /// What each unit gives to who imports it, and the file that does.
    given: HashMap<usize, (&'a str, &'a Names)>,
}

impl<'a> Resolver<'a> {
    pub fn new(index: &'a Index, project: &'a Project, files: &[GraphFile<'a>]) -> Self {
        let folders: HashSet<&str> = index
            .units
            .iter()
            .filter(|u| u.lang == Lang::Python)
            .flat_map(|u| u.files.iter().flat_map(|rel| ancestors(dir_of(rel))))
            .collect();
        let is_package = |dir: &&str| {
            let init = join(dir, "__init__");
            // It may be generated, and then it is no unit.
            index.unit(Lang::Python, &init).is_some() || project.exists(&format!("{init}.py"))
        };
        Self {
            index,
            project,
            modules: SuffixIndex::new(index, &[Lang::Python]),
            packages: folders.into_iter().filter(is_package).collect(),
            given: files
                .iter()
                .filter_map(|f| {
                    let names = f.imports.iter().find_map(|i| match i {
                        RawImport::PyNames(names) => Some(&**names),
                        _ => None,
                    })?;
                    Some((index.file(f.rel)?, (f.rel, names)))
                })
                .collect(),
        }
    }

    pub fn resolve(&self, from: &str, module: &str, names: &[String], level: usize) -> Target {
        self.follow(from, module, names, level, HOPS)
    }

    fn follow(
        &self,
        from: &str,
        module: &str,
        names: &[String],
        level: usize,
        hops: usize,
    ) -> Target {
        if level == 0 {
            return self.absolute(from, module, names, hops);
        }
        // One dot is the directory of the file, and each further dot is one more up.
        let up = "../".repeat(level - 1);
        let path = module.replace('.', "/");
        match resolve(dir_of(from), &format!("{up}{path}")) {
            Some(base) => self.names(&base, names, hops),
            None => Target::Unknown(OUTSIDE),
        }
    }

    /// The module or package at `path`.
    fn at(&self, path: &str) -> Option<usize> {
        self.index
            .unit(Lang::Python, path)
            .or_else(|| self.index.unit(Lang::Python, &join(path, "__init__")))
    }

    /// `from base import name`: a submodule, or something that `base` defines.
    fn names(&self, base: &str, names: &[String], hops: usize) -> Target {
        for name in names {
            let submodule = join(base, name);
            if let Some(unit) = self.at(&submodule) {
                return Target::Units(vec![unit]);
            }
            if self.exists(&submodule) {
                return left_out(&submodule);
            }
        }
        match self.at(base) {
            Some(unit) => {
                let package = self.index.unit(Lang::Python, base).is_none();
                let real = names
                    .first()
                    .filter(|_| package)
                    .and_then(|name| self.origin(unit, name, hops));
                real.unwrap_or_else(|| Target::Units(vec![unit]))
            }
            None if self.exists(base) => left_out(base),
            // A compiled extension, or a file that the build writes.
            None => Target::Unknown(NO_FILE),
        }
    }

    /// Where the `__init__` of a package takes `name` from. `None` when it is its own, or nobody can
    /// tell: then it is the `__init__` that is needed. The rest of what that file imports is not a
    /// need of who asks for one name.
    fn origin(&self, unit: usize, name: &str, hops: usize) -> Option<Target> {
        // `from . import _ext` in the `__init__` itself comes back here: it is a module without a
        // source file.
        let Some(hops) = hops.checked_sub(1) else {
            return Some(Target::Unknown(NO_FILE));
        };
        let (rel, given) = self.given.get(&unit)?;
        let own = given.defined.contains(name);
        let sources = given.imported.get(name).map_or(&[][..], Vec::as_slice);
        if own && sources.is_empty() {
            return None;
        }
        let follow = |source: &Source, name: Option<&String>| {
            let names: Vec<String> = name.into_iter().cloned().collect();
            self.follow(rel, &source.module, &names, source.level, hops)
        };
        if !sources.is_empty() {
            // Tried in one place and then in another: the port has to know all of them.
            let mut units = Vec::from_iter(own.then_some(unit));
            let mut none = Target::External;
            for source in sources {
                match follow(source, source.name.as_ref()) {
                    Target::Units(found) => units.extend(found),
                    Target::External => {}
                    other => none = other,
                }
            }
            units.sort_unstable();
            units.dedup();
            return Some(if units.is_empty() {
                none
            } else {
                Target::Units(units)
            });
        }
        for star in &given.stars {
            let Target::Units(units) = follow(star, None) else {
                return None;
            };
            for unit in units {
                let (_, names) = self.given.get(&unit)?;
                if names.defined.contains(name) || names.imported.contains_key(name) {
                    return Some(Target::Units(vec![unit]));
                }
                if names.open || !names.stars.is_empty() {
                    return None;
                }
            }
        }
        // Not in the file, and not a module with a source: an extension that a build compiles.
        (!given.open).then_some(Target::Unknown(NO_FILE))
    }

    /// Is there a module that is no unit: a test, an example, one that a tool writes?
    fn exists(&self, path: &str) -> bool {
        [".py", "/__init__.py", ".pyx"]
            .iter()
            .any(|end| self.project.exists(&format!("{path}{end}")))
    }

    fn absolute(&self, from: &str, module: &str, names: &[String], hops: usize) -> Target {
        let top = module.split('.').next().unwrap_or(module);
        let Some(root) = self.root_of(from, module, names) else {
            // The package is here, so the rest of the path should be too.
            return match self.root_of(from, top, &[]) {
                Some(root) if self.packages.contains(join(&root, top).as_str()) => {
                    self.names(&join(&root, &module.replace('.', "/")), &[], hops)
                }
                _ => Target::External,
            };
        };
        self.names(&join(&root, &module.replace('.', "/")), names, hops)
    }

    /// The folder on `sys.path` where `module` is, going by the files that look like it.
    fn root_of(&self, from: &str, module: &str, names: &[String]) -> Option<String> {
        let path = module.replace('.', "/");
        // A namespace package has no file of its own: only what is inside tells where it is.
        let candidates: Vec<&str> = std::iter::once(module.to_string())
            .chain(names.iter().map(|name| format!("{module}.{name}")))
            .flat_map(|dotted| self.folders_with(&dotted))
            .collect();
        let top = module.split('.').next().unwrap_or(module);
        let known = self.is_library(top);
        let root = candidates
            .iter()
            .filter(|root| !self.packages.contains(*root) && self.is_root(root, top, known))
            .max_by_key(|root| common_prefix_len(&join(root, &path), from));
        // Python 3 never looks inside a package, but Python 2 did, and so does a file of the
        // package that runs as a script.
        let sibling = || {
            candidates
                .iter()
                .find(|root| !known && module == top && **root == dir_of(from))
        };
        root.or_else(sibling).map(|root| root.to_string())
    }

    /// Every folder where `dotted` would name a file.
    fn folders_with(&self, dotted: &str) -> Vec<&str> {
        let path = dotted.replace('.', "/");
        self.modules
            .all(dotted)
            .iter()
            .filter_map(|&unit| {
                let id = self.index.base_id(unit);
                let id = id.strip_suffix("/__init__").unwrap_or(id);
                Some(id.strip_suffix(path.as_str())?.trim_end_matches('/'))
            })
            .collect()
    }

    fn is_library(&self, top: &str) -> bool {
        stdlib::contains(top)
            || self.project.libraries.contains(&cratemap::normalize(top))
            || cratemap::map().lookup("python", top).is_some()
    }

    /// May `root`, which is no package, be where Python finds the module or package `top`?
    fn is_root(&self, root: &str, top: &str, known: bool) -> bool {
        let usual = root.is_empty()
            || ROOTS.contains(&root.rsplit('/').next().unwrap_or(root))
            || ["pyproject.toml", "setup.py", "setup.cfg"]
                .iter()
                .any(|f| self.project.exists(&join(root, f)));
        // A script called like a library, in some folder, is not that library.
        usual
            || !known
            || !stdlib::contains(top) && self.packages.contains(join(root, top).as_str())
    }
}
