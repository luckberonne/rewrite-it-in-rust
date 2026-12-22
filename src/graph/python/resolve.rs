//! Which module of this repository a Python import means.

use super::stdlib;
use crate::cratemap;
use crate::graph::index::{Index, SuffixIndex};
use crate::graph::paths::{ancestors, common_prefix_len, dir_of, join, resolve};
use crate::graph::{NO_FILE, OUTSIDE, Project, Target, left_out};
use crate::lang::Lang;
use std::collections::HashSet;

/// Folders that a build puts on `sys.path`.
const ROOTS: [&str; 4] = ["src", "lib", "python", "py"];

pub(in crate::graph) struct Resolver<'a> {
    index: &'a Index,
    project: &'a Project,
    modules: SuffixIndex,
    /// Folders with an `__init__.py`.
    packages: HashSet<&'a str>,
}

impl<'a> Resolver<'a> {
    pub fn new(index: &'a Index, project: &'a Project) -> Self {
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
        }
    }

    pub fn resolve(&self, from: &str, module: &str, names: &[String], level: usize) -> Target {
        if level == 0 {
            return self.absolute(from, module, names);
        }
        // One dot is the directory of the file, and each further dot is one more up.
        let up = "../".repeat(level - 1);
        let path = module.replace('.', "/");
        match resolve(dir_of(from), &format!("{up}{path}")) {
            Some(base) => self.names(&base, names),
            None => Target::Unknown(OUTSIDE),
        }
    }

    /// The module or package at `path`.
    fn at(&self, path: &str) -> Option<usize> {
        self.index
            .unit(Lang::Python, path)
            .or_else(|| self.index.unit(Lang::Python, &join(path, "__init__")))
    }

    /// `from base import names`: each name is a submodule, or something `base` defines.
    fn names(&self, base: &str, names: &[String]) -> Target {
        let whole = self.at(base);
        let submodules: Vec<Option<usize>> = names
            .iter()
            // A name that `base.py` defines may also be the name of a file.
            .map(|name| self.at(&join(base, name)))
            .collect();
        let mut units: Vec<usize> = submodules.iter().flatten().copied().collect();
        if names.is_empty() || submodules.contains(&None) {
            match whole {
                Some(unit) => units.push(unit),
                None => {
                    let missing = names
                        .iter()
                        .zip(&submodules)
                        .find(|(_, unit)| unit.is_none())
                        .map(|(name, _)| join(base, name));
                    return self.missing(base, missing.as_deref());
                }
            }
        }
        Target::Units(units)
    }

    /// A module of this project that is no unit: a compiled extension, a generated file, a test…
    fn missing(&self, base: &str, submodule: Option<&str>) -> Target {
        let exists = |path: &str| {
            [".py", "/__init__.py", ".pyx"]
                .iter()
                .any(|end| self.project.exists(&format!("{path}{end}")))
        };
        match [submodule, Some(base)]
            .into_iter()
            .flatten()
            .find(|p| exists(p))
        {
            Some(path) => left_out(path),
            None => Target::Unknown(NO_FILE),
        }
    }

    fn absolute(&self, from: &str, module: &str, names: &[String]) -> Target {
        let top = module.split('.').next().unwrap_or(module);
        let Some(root) = self.root_of(from, module, names) else {
            // The package is here, so the rest of the path should be too.
            return match self.root_of(from, top, &[]) {
                Some(root) if self.packages.contains(join(&root, top).as_str()) => {
                    self.missing(&join(&root, &module.replace('.', "/")), None)
                }
                _ => Target::External,
            };
        };
        self.names(&join(&root, &module.replace('.', "/")), names)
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
