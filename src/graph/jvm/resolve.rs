//! Which file of this repository declares a Java, Kotlin or Scala name.

use super::JvmScope;
use crate::graph::index::Index;
use crate::graph::paths::{file_name, strip_ext};
use crate::graph::{GraphFile, NO_FILE, RawImport, Target};
use std::collections::{HashMap, HashSet};

/// Two packages that share this many segments belong to the same people: `org.apache.kafka`.
const OWNER: usize = 3;

pub(in crate::graph) struct Resolver<'a> {
    index: &'a Index,
    /// (package, name) -> the units that declare it.
    declared: HashMap<(&'a str, &'a str), Vec<usize>>,
    packages: HashSet<&'a str>,
    /// The first segments of every package.
    owners: HashSet<String>,
    /// Functions that some type declares: `x.name()` is more likely one of them.
    members: HashSet<&'a str>,
}

fn owner(path: &str) -> Option<String> {
    let mut segments = path.splitn(OWNER + 1, '.');
    let owner: Vec<&str> = segments.by_ref().take(OWNER).collect();
    (owner.len() == OWNER).then(|| owner.join("."))
}

impl<'a> Resolver<'a> {
    pub fn new(index: &'a Index, files: &[GraphFile<'a>]) -> Self {
        let mut declared: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
        let mut packages = HashSet::new();
        let mut members = HashSet::new();
        for f in files {
            let Some(unit) = index.file(f.rel) else {
                continue;
            };
            for import in f.imports {
                let RawImport::JvmScope(scope) = import else {
                    continue;
                };
                packages.insert(scope.package.as_str());
                members.extend(scope.members.iter().map(String::as_str));
                let stem = file_name(strip_ext(f.rel));
                for name in scope.declares.iter().map(String::as_str).chain([stem]) {
                    let units = declared.entry((&scope.package, name)).or_default();
                    if !units.contains(&unit) {
                        units.push(unit);
                    }
                }
            }
        }
        Self {
            index,
            declared,
            owners: packages.iter().filter_map(|p| owner(p)).collect(),
            packages,
            members,
        }
    }

    /// `import a.b.Type`, `import a.b.Type.member`, `import a.b.function`
    pub fn import(&self, from: &str, path: &str) -> Target {
        if let Some(units) = self.path(from, path) {
            return Target::Units(units);
        }
        let package = path.rfind('.').map_or("", |i| &path[..i]);
        // Written by the build (Protobuf, Dagger, `BuildConfig`), or in a language we do not read.
        let ours = self.packages.contains(package) && !package.is_empty()
            || owner(package).is_some_and(|o| self.owners.contains(&o));
        if ours {
            Target::Unknown(NO_FILE)
        } else {
            Target::External
        }
    }

    /// The longest part of `path` that is a name some file declares.
    fn path(&self, from: &str, path: &str) -> Option<Vec<usize>> {
        path.rmatch_indices('.').find_map(|(dot, _)| {
            let name = path[dot + 1..].split('.').next().unwrap_or("");
            self.name(from, &path[..dot], name)
        })
    }

    fn name(&self, from: &str, package: &str, name: &str) -> Option<Vec<usize>> {
        let units = self.declared.get(&(package, name))?;
        // Several files may add functions with one name. A type is in one, or in one per module.
        if name.starts_with(char::is_lowercase) {
            Some(units.to_vec())
        } else {
            self.index.closest(units, from).map(|unit| vec![unit])
        }
    }

    /// What a file uses without importing it.
    pub fn scope(&self, from: &str, scope: &JvmScope) -> Vec<usize> {
        let mut out = Vec::new();
        let visible = || {
            std::iter::once(scope.package.as_str())
                .chain(scope.wildcards.iter().map(String::as_str))
        };
        for name in &scope.refs {
            let units = if name.contains('.') {
                self.path(from, name)
            } else {
                visible().find_map(|package| self.name(from, package, name))
            };
            out.extend(units.into_iter().flatten());
        }
        for name in &scope.calls {
            let units = visible().find_map(|package| self.name(from, package, name));
            out.extend(units.into_iter().flatten());
        }
        for name in &scope.methods {
            if !self.members.contains(name.as_str()) {
                let units = visible().find_map(|package| self.name(from, package, name));
                out.extend(units.into_iter().flatten());
            }
        }
        // `import static a.Util.*` and `import a.Util._` need `Util` whatever they use of it.
        for path in &scope.wildcards {
            if let Some((package, name)) = path.rsplit_once('.') {
                out.extend(self.name(from, package, name).into_iter().flatten());
            }
        }
        out
    }
}
