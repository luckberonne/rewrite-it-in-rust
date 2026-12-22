//! Java, Kotlin and Scala: imports, and names a file uses without importing them.

use super::paths::{file_name, strip_ext};
use super::{GraphFile, Index, RawImport, SuffixIndex};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

static JVM_NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?s)""".*?"""|"(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*'|//[^\n]*|/\*.*?\*/"#)
        .unwrap()
});
static JVM_PACKAGE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*package\s+([\w.]+)").unwrap());
static JVM_IMPORT_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*(?:package|import)\s+(?:static\s+)?(\w+(?:\.\w+)*)(\.[*_])?[^\n;]*")
        .unwrap()
});
/// A declaration that starts at column 0, so nested types are not included.
static JVM_DECL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^(?:(?:public|protected|private|internal|abstract|final|sealed|non-sealed|strictfp|static|open|data|case|enum|annotation|value|inline|expect|actual|fun)\s+)*(?:class|interface|object|enum|record|trait|@interface|typealias)\s+([A-Z]\w*)")
        .unwrap()
});
static JVM_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?:^|[^.\w])([A-Z]\w*)").unwrap());
static JVM_IMPORT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*import\s+(?:static\s+)?([\w.]+)").unwrap());

pub(super) fn extract(content: &str, out: &mut Vec<RawImport>) {
    for c in JVM_IMPORT.captures_iter(content) {
        let path = &c[1];
        if !path.ends_with('.') {
            out.push(RawImport::Jvm(path.to_string()));
        }
    }
    out.push(jvm_scope(content));
}

fn jvm_scope(content: &str) -> RawImport {
    let code = JVM_NOISE.replace_all(content, " ");
    let package = JVM_PACKAGE
        .captures(&code)
        .map_or_else(String::new, |c| c[1].to_string());
    let mut wildcards = Vec::new();
    // A name imported one by one shadows a same-package type with that name.
    let mut imported = HashSet::new();
    for c in JVM_IMPORT_LINE.captures_iter(&code) {
        if c.get(2).is_some() {
            wildcards.push(c[1].to_string());
        } else if let Some(last) = c[1].rsplit('.').next() {
            imported.insert(last.to_string());
        }
    }
    let declares: Vec<String> = JVM_DECL
        .captures_iter(&code)
        .map(|c| c[1].to_string())
        .collect();
    let body = JVM_IMPORT_LINE.replace_all(&code, "");
    let mut refs: Vec<String> = JVM_NAME
        .captures_iter(&body)
        .map(|c| c[1].to_string())
        .filter(|n| !imported.contains(n) && !declares.contains(n))
        .collect();
    refs.sort();
    refs.dedup();
    RawImport::JvmScope {
        package,
        wildcards,
        declares,
        refs,
    }
}

pub(super) fn resolve_import(
    index: &Index,
    paths: &SuffixIndex,
    from: &str,
    path: &str,
) -> Option<usize> {
    // `import static p.Type.member` names something inside the type.
    let parent = || path.rfind('.').map(|i| &path[..i]);
    if paths.contains(path) {
        paths.closest(index, path, from)
    } else {
        paths.closest(index, parent()?, from)
    }
}

/// (package, type name) -> units declaring it, by file name or top-level declaration.
pub(super) struct Types<'a>(HashMap<(&'a str, &'a str), Vec<usize>>);

impl<'a> Types<'a> {
    pub(super) fn new(files: &[GraphFile<'a>], index: &Index) -> Self {
        let mut types: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
        for f in files {
            let Some(unit) = index.file(f.rel) else {
                continue;
            };
            for imp in f.imports {
                if let RawImport::JvmScope {
                    package, declares, ..
                } = imp
                {
                    let stem = file_name(strip_ext(f.rel));
                    for name in declares.iter().map(String::as_str).chain([stem]) {
                        let units = types.entry((package, name)).or_default();
                        if !units.contains(&unit) {
                            units.push(unit);
                        }
                    }
                }
            }
        }
        Self(types)
    }

    /// Units declaring the `names` a file mentions, in its own package or a wildcard import.
    pub(super) fn resolve(
        &self,
        index: &Index,
        from: &str,
        (package, wildcards): (&str, &[String]),
        names: &[String],
    ) -> Vec<usize> {
        names
            .iter()
            .filter_map(|name| {
                std::iter::once(package)
                    .chain(wildcards.iter().map(String::as_str))
                    .find_map(|p| self.0.get(&(p, name.as_str())))
                    .and_then(|c| index.closest(c, from))
            })
            .collect()
    }
}
