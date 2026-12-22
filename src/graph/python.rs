//! Python: absolute imports by dotted name, relative ones by directory.

use super::paths::{dir_of, join};
use super::{Index, RawImport, SuffixIndex};
use crate::lang::Lang;
use regex::Regex;
use std::sync::LazyLock;

static PY_IMPORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^import[ \t]+([A-Za-z_][\w.]*(?:[ \t]+as[ \t]+\w+)?(?:[ \t]*,[ \t]*[A-Za-z_][\w.]*(?:[ \t]+as[ \t]+\w+)?)*)").unwrap()
});
static PY_FROM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^from[ \t]+(\.*)([\w.]*)[ \t]+import[ \t]+(?:\(([^)]*)\)|([^\n#]+))").unwrap()
});

/// Standard library modules that projects often shadow with a submodule of their own.
const PY_STDLIB: &[&str] = &[
    "abc",
    "ast",
    "asyncio",
    "collections",
    "config",
    "copy",
    "csv",
    "dataclasses",
    "datetime",
    "enum",
    "functools",
    "io",
    "json",
    "logging",
    "math",
    "os",
    "pathlib",
    "platform",
    "queue",
    "random",
    "re",
    "select",
    "signal",
    "socket",
    "string",
    "sys",
    "time",
    "token",
    "types",
    "typing",
    "uuid",
    "warnings",
];

/// Only module-level (unindented) imports count. Imports inside functions or `if TYPE_CHECKING:`
/// blocks are how Python breaks cycles, so they are not edges.
pub(super) fn extract(content: &str, out: &mut Vec<RawImport>) {
    for c in PY_IMPORT.captures_iter(content) {
        for part in c[1].split(',') {
            let module = part.split_whitespace().next().unwrap_or("").to_string();
            if !module.is_empty() {
                out.push(RawImport::Py {
                    module,
                    names: Vec::new(),
                    level: 0,
                });
            }
        }
    }
    for c in PY_FROM.captures_iter(content) {
        let level = c[1].len();
        let module = c[2].to_string();
        let list = c.get(3).or_else(|| c.get(4)).map_or("", |m| m.as_str());
        let names = list
            .lines()
            .map(|l| l.split('#').next().unwrap_or(""))
            .flat_map(|l| l.split(','))
            .filter_map(|n| {
                let n = n.trim().trim_matches(|ch| ch == '(' || ch == ')').trim();
                let n = n.split_whitespace().next().unwrap_or("");
                let valid = !n.is_empty()
                    && n != "*"
                    && n.chars().all(|ch| ch.is_alphanumeric() || ch == '_');
                valid.then(|| n.to_string())
            })
            .collect();
        out.push(RawImport::Py {
            module,
            names,
            level,
        });
    }
}

fn module_at(index: &Index, path: &str) -> Option<usize> {
    index
        .unit(Lang::Python, path)
        .or_else(|| index.unit(Lang::Python, &format!("{path}/__init__")))
}

pub(super) fn resolve(
    index: &Index,
    modules: &SuffixIndex,
    from: &str,
    (module, names, level): (&str, &[String], usize),
) -> Vec<usize> {
    if level > 0 {
        return resolve_relative(index, from, module, names, level);
    }
    let top = module.split('.').next().unwrap_or(module);
    if PY_STDLIB.contains(&top) {
        // `import json` is the standard library unless the project has a
        // top-level (or `src/`) module of that name.
        let path = module.replace('.', "/");
        return module_at(index, &path)
            .or_else(|| module_at(index, &format!("src/{path}")))
            .into_iter()
            .collect();
    }
    let submodules: Vec<usize> = names
        .iter()
        .filter_map(|n| modules.closest(index, &format!("{module}.{n}"), from))
        .collect();
    if !submodules.is_empty() {
        return submodules;
    }
    let mut m = module;
    loop {
        if let Some(unit) = modules.closest(index, m, from) {
            return vec![unit];
        }
        match m.rfind('.') {
            Some(i) => m = &m[..i],
            None => return Vec::new(),
        }
    }
}

fn resolve_relative(
    index: &Index,
    from: &str,
    module: &str,
    names: &[String],
    level: usize,
) -> Vec<usize> {
    let mut parts: Vec<&str> = dir_of(from).split('/').filter(|s| !s.is_empty()).collect();
    for _ in 1..level {
        parts.pop();
    }
    parts.extend(module.split('.').filter(|s| !s.is_empty()));
    let base = parts.join("/");
    let mut out: Vec<usize> = names
        .iter()
        .filter_map(|n| module_at(index, &join(&base, n)))
        .collect();
    if out.is_empty() {
        out.extend(module_at(index, &base));
    }
    out
}
