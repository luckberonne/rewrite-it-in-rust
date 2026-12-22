//! Go: a unit is a package, that is, a directory.

use super::index::{Index, family};
use super::paths::{dir_of, join, normalize_path};
use super::{NO_FILE, Project, RawImport, Target, js, left_out};
use crate::lang::Lang;
use regex::Regex;
use std::collections::BTreeMap;
use std::sync::LazyLock;

static SINGLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*import\s+(?:[\w.]+\s+)?["`]([^"`]+)["`]"#).unwrap());
static BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?ms)^\s*import\s*\((.*?)\)").unwrap());
static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#"["`]([^"`]+)["`]"#).unwrap());

pub(super) fn extract(content: &str, out: &mut Vec<RawImport>) {
    // A comment in the block may hold a `)` or an import that is switched off. Imports come
    // first in the file, so the rest does not matter.
    let head = content
        .find("\nfunc ")
        .map_or(content, |end| &content[..end]);
    let code = js::strip_js_comments(head);
    let single = SINGLE.captures_iter(&code);
    out.extend(single.map(|c| RawImport::Go(c[1].to_string())));
    for block in BLOCK.captures_iter(&code) {
        let paths = QUOTED.captures_iter(&block[1]);
        out.extend(paths.map(|q| RawImport::Go(q[1].to_string())));
    }
}

/// The module path that a go.mod declares.
pub(super) fn module_path(go_mod: &str) -> Option<String> {
    let line = go_mod
        .lines()
        .find_map(|l| l.trim().strip_prefix("module "))?;
    // `module k8s.io/api // import "…"`
    let path = line.split("//").next().unwrap_or(line);
    Some(path.trim().trim_matches(['"', '`']).to_string())
}

fn package_id(dir: &str) -> String {
    if dir.is_empty() {
        "./*.go".to_string()
    } else {
        format!("{dir}/*.go")
    }
}

pub(super) fn unit_id(rel: &str) -> String {
    package_id(dir_of(rel))
}

/// What `path` has after `module`, when it is the module or something inside.
fn inside<'a>(path: &'a str, module: &str) -> Option<&'a str> {
    let rest = path.strip_prefix(module)?;
    if rest.is_empty() {
        Some("")
    } else {
        rest.strip_prefix('/')
    }
}

pub(super) struct Resolver<'a> {
    index: &'a Index,
    project: &'a Project,
    /// (module path, directory), the most specific first: a module may contain another.
    modules: Vec<(String, String)>,
}

impl<'a> Resolver<'a> {
    /// `imports` are the ones of every Go file.
    pub fn new(
        index: &'a Index,
        project: &'a Project,
        imports: impl Iterator<Item = &'a str>,
    ) -> Self {
        let mut modules = project.go_modules.clone();
        if modules.is_empty() {
            modules.extend(before_modules(index, imports).map(|module| (module, String::new())));
        }
        modules.sort_by_key(|(module, _)| std::cmp::Reverse(module.len()));
        Self {
            index,
            project,
            modules,
        }
    }

    pub fn resolve(&self, from: &str, path: &str) -> Target {
        if path == "C" {
            return self.c_files(dir_of(from));
        }
        let candidates = || {
            self.modules
                .iter()
                .filter_map(|(module, dir)| Some(normalize_path(&join(dir, inside(path, module)?))))
        };
        let unit = candidates().find_map(|dir| self.index.unit(Lang::Go, &package_id(&dir)));
        if let Some(unit) = unit {
            return Target::Units(vec![unit]);
        }
        match candidates().next() {
            None => Target::External,
            // Protobuf and mocks are often packages with nothing but generated files.
            Some(dir) if self.project.has_folder(&dir) => left_out(&join(&dir, "_")),
            Some(_) => Target::Unknown(NO_FILE),
        }
    }

    /// `import "C"` builds the C files of the package.
    fn c_files(&self, dir: &str) -> Target {
        let units = self.index.units.iter().enumerate().filter(|(_, unit)| {
            family(unit.lang) == Lang::C && unit.files.iter().any(|rel| dir_of(rel) == dir)
        });
        Target::Units(units.map(|(i, _)| i).collect())
    }
}

/// The path of a project from before go.mod, which had to be at `$GOPATH/src/host/owner/name`:
/// the one that most imports of its own folders start with.
fn before_modules<'a>(index: &Index, imports: impl Iterator<Item = &'a str>) -> Option<String> {
    let mut votes: BTreeMap<&str, usize> = BTreeMap::new();
    for path in imports.filter(|path| path.split('/').next().is_some_and(|h| h.contains('.'))) {
        let Some((end, _)) = path.match_indices('/').nth(2) else {
            continue;
        };
        if index
            .unit(Lang::Go, &package_id(&path[end + 1..]))
            .is_some()
        {
            *votes.entry(&path[..end]).or_default() += 1;
        }
    }
    let best = votes.into_iter().max_by_key(|(_, votes)| *votes)?;
    Some(best.0.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_imports() {
        let src = "package main\nimport (\n\t\"fmt\" // prints (and more)\n\t// \"off\"\n\tm \"example.com/app/internal/math\"\n)\nimport \"os\"\nimport _ `raw`\n\nfunc f() { x := `\nimport \"no\"\n` }\n";
        let mut out = Vec::new();
        extract(src, &mut out);
        let paths: Vec<String> = out.iter().map(RawImport::written).collect();
        assert_eq!(paths, ["os", "raw", "fmt", "example.com/app/internal/math"]);
    }

    #[test]
    fn reads_the_module_path() {
        let read = |s: &str| module_path(s);
        assert_eq!(
            read("// x\nmodule a.b/c // import \"d\"\n").as_deref(),
            Some("a.b/c")
        );
        assert_eq!(read("module \"a.b/c\"\r\n").as_deref(), Some("a.b/c"));
        assert_eq!(read("go 1.2\n"), None);
    }
}
