//! Internal import graph: which module depends on which, so we can port leaves first.
//!
//! This is deliberately heuristic (regexes, not parsers). It is good enough to
//! order work and spot cycles; it is not a build system.

use crate::lang::Lang;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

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

static C_INCLUDE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*#\s*(?:include|import)\s*"([^"]+)""#).unwrap());
static C_SYS_INCLUDE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*#\s*(?:include|import)\s*<([^>]+)>").unwrap());
static PY_IMPORT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^import[ \t]+([A-Za-z_][\w.]*(?:[ \t]+as[ \t]+\w+)?(?:[ \t]*,[ \t]*[A-Za-z_][\w.]*(?:[ \t]+as[ \t]+\w+)?)*)").unwrap()
});
static PY_FROM: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^from[ \t]+(\.*)([\w.]*)[ \t]+import[ \t]+(?:\(([^)]*)\)|([^\n#]+))").unwrap()
});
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

static JS_TYPE_ONLY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:import|export)\s+type\s+(?:\{|\*|[\w$]+\s+from)").unwrap());
/// `require 'mylib/thing'`, resolved against `lib/`.
static RUBY_REQUIRE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*require\s*\(?\s*['"]([^'"]+)['"]"#).unwrap());
static JS_STATIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:^|[^\w$.])(?:import|export)\s+(?:[^'";]*?\s+from\s+)?['"]([^'"\n]+)['"]"#)
        .unwrap()
});
static JS_DYNAMIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:^|[^\w$.])(?:require|import)\s*\(\s*['"]([^'"\n]+)['"]\s*\)"#).unwrap()
});
static GO_SINGLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*import\s+(?:[\w.]+\s+)?"([^"]+)""#).unwrap());
static GO_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?ms)^\s*import\s*\((.*?)\)").unwrap());
static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""([^"]+)""#).unwrap());
static JVM_IMPORT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*import\s+(?:static\s+)?([\w.]+)").unwrap());
static RUBY_REL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"require_relative\s*\(?\s*['"]([^'"]+)['"]"#).unwrap());

/// Blank out `//` and `/* */` comments, leaving strings alone.
pub(crate) fn strip_js_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    let mut chars = src.chars().peekable();
    let mut quote = None;
    while let Some(c) = chars.next() {
        if let Some(q) = quote {
            out.push(c);
            if c == '\\' {
                out.extend(chars.next());
            } else if c == q || (c == '\n' && q != '`') {
                quote = None;
            }
            continue;
        }
        match (c, chars.peek()) {
            ('/', Some('/')) => while chars.next_if(|&n| n != '\n').is_some() {},
            ('/', Some('*')) => {
                chars.next();
                let mut previous = ' ';
                for n in chars.by_ref() {
                    if previous == '*' && n == '/' {
                        break;
                    }
                    previous = n;
                }
                out.push(' ');
            }
            _ => {
                if matches!(c, '"' | '\'' | '`') {
                    quote = Some(c);
                }
                out.push(c);
            }
        }
    }
    out
}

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

/// Pull import statements out of a source file.
///
/// Python: only module-level (unindented) imports count. Imports inside functions
/// or `if TYPE_CHECKING:` blocks are how Python breaks cycles, so they are not edges.
pub fn extract_imports(lang: Lang, content: &str) -> Vec<RawImport> {
    let mut out = Vec::new();
    match lang {
        Lang::C | Lang::Cpp | Lang::ObjectiveC => {
            for c in C_INCLUDE.captures_iter(content) {
                out.push(RawImport::Include(c[1].to_string()));
            }
            for c in C_SYS_INCLUDE.captures_iter(content) {
                out.push(RawImport::SysInclude(c[1].to_string()));
            }
        }
        Lang::Python => {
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
        Lang::JavaScript | Lang::TypeScript => {
            let code = strip_js_comments(content);
            for c in JS_STATIC.captures_iter(&code) {
                // `import type` is erased at compile time: no runtime dependency.
                if !JS_TYPE_ONLY.is_match(&c[0]) {
                    out.push(RawImport::Js(c[1].to_string()));
                }
            }
            for c in JS_DYNAMIC.captures_iter(&code) {
                out.push(RawImport::Js(c[1].to_string()));
            }
        }
        Lang::Go => {
            for c in GO_SINGLE.captures_iter(content) {
                out.push(RawImport::Go(c[1].to_string()));
            }
            for block in GO_BLOCK.captures_iter(content) {
                for q in QUOTED.captures_iter(&block[1]) {
                    out.push(RawImport::Go(q[1].to_string()));
                }
            }
        }
        Lang::Java | Lang::Kotlin | Lang::Scala => {
            for c in JVM_IMPORT.captures_iter(content) {
                let path = &c[1];
                if !path.ends_with('.') {
                    out.push(RawImport::Jvm(path.to_string()));
                }
            }
            out.push(jvm_scope(content));
        }
        Lang::Ruby => {
            for c in RUBY_REL.captures_iter(content) {
                out.push(RawImport::RubyRel(c[1].to_string()));
            }
            for c in RUBY_REQUIRE.captures_iter(content) {
                out.push(RawImport::RubyLib(c[1].to_string()));
            }
        }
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

pub fn strip_ext(rel: &str) -> &str {
    match rel.rfind('.') {
        Some(i) if !rel[i..].contains('/') && i > 0 && !rel[..i].ends_with('/') => &rel[..i],
        _ => rel,
    }
}

pub fn dir_of(rel: &str) -> &str {
    rel.rfind('/').map(|i| &rel[..i]).unwrap_or("")
}

fn file_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

fn join(dir: &str, spec: &str) -> String {
    if dir.is_empty() {
        spec.to_string()
    } else {
        format!("{dir}/{spec}")
    }
}

/// Resolve `.` and `..` segments.
pub fn normalize_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

fn is_c_header(rel: &str) -> bool {
    matches!(
        rel.rsplit('.').next(),
        Some("h" | "hpp" | "hh" | "hxx" | "inl" | "ipp" | "tpp")
    )
}

/// A file that says its language in its first line instead of in its name.
fn is_loose_script(rel: &str) -> bool {
    !file_name(rel).contains('.')
}

fn common_prefix_len(a: &str, b: &str) -> usize {
    a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count()
}

const JS_EXTS: [&str; 11] = [
    ".js", ".mjs", ".cjs", ".jsx", ".ts", ".tsx", ".mts", ".cts", ".vue", ".svelte", ".json",
];

/// Build the unit graph. `go_modules` = (module path, directory) from go.mod files.
/// Languages whose files with the same stem belong to one unit.
fn family(lang: Lang) -> Lang {
    match lang {
        Lang::C | Lang::Cpp | Lang::ObjectiveC => Lang::C,
        Lang::JavaScript | Lang::TypeScript => Lang::JavaScript,
        other => other,
    }
}

pub fn build(files: &[GraphFile], go_modules: &[(String, String)]) -> Graph {
    // C/C++: pair headers with their implementation file.
    let mut c_sources: HashSet<String> = HashSet::new();
    let mut c_stems: HashMap<String, Vec<String>> = HashMap::new();
    for f in files {
        if matches!(f.lang, Lang::C | Lang::Cpp | Lang::ObjectiveC) && !is_c_header(f.rel) {
            let id = strip_ext(f.rel).to_string();
            c_stems
                .entry(file_name(&id).to_string())
                .or_default()
                .push(id.clone());
            c_sources.insert(id);
        }
    }

    let unit_id = |f: &GraphFile| -> String {
        match f.lang {
            Lang::Go => {
                let dir = dir_of(f.rel);
                if dir.is_empty() {
                    "./*.go".to_string()
                } else {
                    format!("{dir}/*.go")
                }
            }
            Lang::C | Lang::Cpp | Lang::ObjectiveC if is_c_header(f.rel) => {
                let own = strip_ext(f.rel).to_string();
                if c_sources.contains(&own) {
                    return own;
                }
                match c_stems.get(file_name(&own)) {
                    Some(c) if c.len() == 1 => c[0].clone(),
                    _ => own,
                }
            }
            _ => strip_ext(f.rel).to_string(),
        }
    };

    // `src/foo.c` and `src/foo.h` are one unit; `src/foo.py` next to `src/foo.js` are two.
    let mut units: Vec<UnitNode> = Vec::new();
    let mut base_ids: Vec<String> = Vec::new();
    let mut unit_index: HashMap<(Lang, String), usize> = HashMap::new();
    let mut taken: HashSet<String> = HashSet::new();
    let mut file_unit: HashMap<String, usize> = HashMap::new();
    for f in files {
        let id = unit_id(f);
        // Nothing can import a script without extension: `bin/tool` and `bin/tool.py` are two.
        let key = if is_loose_script(f.rel) {
            format!("{id}\0")
        } else {
            id.clone()
        };
        let key = (family(f.lang), key);
        let idx = *unit_index.entry(key).or_insert_with(|| {
            // Another language already has this name: keep the extension to tell them apart.
            let shown = if taken.insert(id.clone()) {
                id.clone()
            } else {
                f.rel.to_string()
            };
            taken.insert(shown.clone());
            base_ids.push(id);
            units.push(UnitNode {
                id: shown,
                lang: f.lang,
                files: Vec::new(),
                code: 0,
                deps: Vec::new(),
                used_by: 0,
                wave: 0,
                tangled: false,
            });
            units.len() - 1
        });
        units[idx].files.push(f.rel.to_string());
        units[idx].code += f.code;
        file_unit.insert(f.rel.to_string(), idx);
    }

    let mut by_basename: HashMap<String, Vec<String>> = HashMap::new();
    for rel in file_unit.keys() {
        by_basename
            .entry(file_name(rel).to_string())
            .or_default()
            .push(rel.clone());
    }
    for v in by_basename.values_mut() {
        v.sort();
    }

    // Dotted-suffix indexes for Python and JVM languages.
    let mut py_index: HashMap<String, Vec<usize>> = HashMap::new();
    let mut jvm_index: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, u) in units.iter().enumerate() {
        let index = match u.lang {
            Lang::Python if u.files.iter().all(|f| is_loose_script(f)) => continue,
            Lang::Python => &mut py_index,
            Lang::Java | Lang::Kotlin | Lang::Scala => &mut jvm_index,
            _ => continue,
        };
        let dotted = base_ids[i].replace('/', ".");
        let dotted = dotted.strip_suffix(".__init__").unwrap_or(&dotted);
        let parts: Vec<&str> = dotted.split('.').collect();
        for start in 0..parts.len() {
            index.entry(parts[start..].join(".")).or_default().push(i);
        }
    }

    // (package, type name) -> units declaring it, by file name or top-level declaration.
    let mut jvm_types: HashMap<(&str, &str), Vec<usize>> = HashMap::new();
    for f in files {
        for imp in f.imports {
            if let RawImport::JvmScope {
                package, declares, ..
            } = imp
            {
                let stem = file_name(strip_ext(f.rel));
                for name in declares.iter().map(String::as_str).chain([stem]) {
                    let units = jvm_types.entry((package, name)).or_default();
                    if !units.contains(&file_unit[f.rel]) {
                        units.push(file_unit[f.rel]);
                    }
                }
            }
        }
    }

    let best = |cands: &[usize], from: &str| -> Option<usize> {
        cands
            .iter()
            .copied()
            .max_by_key(|&c| common_prefix_len(&units[c].id, from))
    };
    let unit_at = |lang: Lang, id: &str| unit_index.get(&(family(lang), id.to_string())).copied();
    let py_at = |path: &str| -> Option<usize> {
        unit_at(Lang::Python, path).or_else(|| unit_at(Lang::Python, &format!("{path}/__init__")))
    };

    let mut deps: Vec<HashSet<usize>> = vec![HashSet::new(); units.len()];
    for f in files {
        let from = file_unit[f.rel];
        for imp in f.imports {
            let targets: Vec<usize> = match imp {
                RawImport::Include(spec) => {
                    let joined = normalize_path(&join(dir_of(f.rel), spec));
                    if let Some(&u) = file_unit.get(&joined) {
                        vec![u]
                    } else {
                        let suffix = format!("/{spec}");
                        by_basename
                            .get(file_name(spec))
                            .and_then(|c| {
                                c.iter()
                                    .filter(|p| p.as_str() == spec || p.ends_with(&suffix))
                                    .max_by_key(|p| common_prefix_len(p, f.rel))
                            })
                            .and_then(|p| file_unit.get(p).copied())
                            .into_iter()
                            .collect()
                    }
                }
                RawImport::Py {
                    module,
                    names,
                    level,
                } => {
                    let mut out = Vec::new();
                    let top = module.split('.').next().unwrap_or(module);
                    if *level == 0 && PY_STDLIB.contains(&top) {
                        // `import json` is the standard library unless the project has a
                        // top-level (or `src/`) module of that name.
                        let path = module.replace('.', "/");
                        out.extend(py_at(&path).or_else(|| py_at(&format!("src/{path}"))));
                    } else if *level == 0 {
                        for n in names {
                            if let Some(c) = py_index.get(&format!("{module}.{n}")) {
                                out.extend(best(c, f.rel));
                            }
                        }
                        if out.is_empty() {
                            let mut m = module.as_str();
                            loop {
                                if let Some(c) = py_index.get(m) {
                                    out.extend(best(c, f.rel));
                                    break;
                                }
                                match m.rfind('.') {
                                    Some(i) => m = &m[..i],
                                    None => break,
                                }
                            }
                        }
                    } else {
                        let mut parts: Vec<String> = dir_of(f.rel)
                            .split('/')
                            .filter(|s| !s.is_empty())
                            .map(String::from)
                            .collect();
                        for _ in 1..*level {
                            parts.pop();
                        }
                        parts.extend(
                            module
                                .split('.')
                                .filter(|s| !s.is_empty())
                                .map(String::from),
                        );
                        let base = parts.join("/");
                        for n in names {
                            out.extend(py_at(&join(&base, n)));
                        }
                        if out.is_empty() {
                            out.extend(py_at(&base));
                        }
                    }
                    out
                }
                RawImport::Js(spec) if spec.starts_with('.') => {
                    let joined = normalize_path(&join(dir_of(f.rel), spec));
                    let stem = JS_EXTS
                        .iter()
                        .find_map(|e| joined.strip_suffix(e))
                        .unwrap_or(&joined);
                    unit_at(Lang::JavaScript, stem)
                        .or_else(|| unit_at(Lang::JavaScript, &format!("{stem}/index")))
                        .into_iter()
                        .collect()
                }
                RawImport::Go(path) => go_modules
                    .iter()
                    .find_map(|(module, dir)| {
                        let rest = if path == module {
                            ""
                        } else {
                            path.strip_prefix(module.as_str())?.strip_prefix('/')?
                        };
                        let pkg_dir = normalize_path(&join(dir, rest));
                        let id = if pkg_dir.is_empty() {
                            "./*.go".to_string()
                        } else {
                            format!("{pkg_dir}/*.go")
                        };
                        unit_at(Lang::Go, &id)
                    })
                    .into_iter()
                    .collect(),
                RawImport::Jvm(path) => {
                    let direct = jvm_index.get(path.as_str());
                    let parent = path.rfind('.').and_then(|i| jvm_index.get(&path[..i]));
                    direct
                        .or(parent)
                        .and_then(|c| best(c, f.rel))
                        .into_iter()
                        .collect()
                }
                RawImport::JvmScope {
                    package,
                    wildcards,
                    refs,
                    ..
                } => refs
                    .iter()
                    .filter_map(|name| {
                        std::iter::once(package)
                            .chain(wildcards)
                            .find_map(|p| jvm_types.get(&(p.as_str(), name.as_str())))
                            .and_then(|c| best(c, f.rel))
                    })
                    .collect(),
                RawImport::RubyRel(spec) => {
                    let joined = normalize_path(&join(dir_of(f.rel), spec));
                    let stem = joined.strip_suffix(".rb").unwrap_or(&joined);
                    unit_at(Lang::Ruby, stem).into_iter().collect()
                }
                RawImport::RubyLib(spec) => {
                    unit_at(Lang::Ruby, &normalize_path(&format!("lib/{spec}")))
                        .into_iter()
                        .collect()
                }
                // `#include <project/header.h>` is how most C++ libraries include themselves.
                RawImport::SysInclude(spec) if spec.contains('/') => {
                    let suffix = format!("/{spec}");
                    by_basename
                        .get(file_name(spec))
                        .and_then(|c| {
                            c.iter()
                                .filter(|p| p.as_str() == spec || p.ends_with(&suffix))
                                .max_by_key(|p| common_prefix_len(p, f.rel))
                        })
                        .and_then(|p| file_unit.get(p).copied())
                        .into_iter()
                        .collect()
                }
                RawImport::SysInclude(_) | RawImport::Js(_) => Vec::new(),
            };
            for t in targets {
                if t != from {
                    deps[from].insert(t);
                }
            }
        }
    }

    for (i, d) in deps.into_iter().enumerate() {
        let mut d: Vec<usize> = d.into_iter().collect();
        d.sort_unstable();
        units[i].deps = d;
    }
    let mut used_by = vec![0usize; units.len()];
    for u in &units {
        for &d in &u.deps {
            used_by[d] += 1;
        }
    }
    for (u, n) in units.iter_mut().zip(used_by) {
        u.used_by = n;
    }

    // Waves over the condensation of strongly connected components.
    let adj: Vec<Vec<usize>> = units.iter().map(|u| u.deps.clone()).collect();
    let sccs = tarjan(&adj);
    let mut scc_of = vec![0usize; units.len()];
    for (s, comp) in sccs.iter().enumerate() {
        for &n in comp {
            scc_of[n] = s;
        }
    }
    // Tarjan emits SCCs after everything they depend on, so dependencies already have waves.
    let mut scc_wave = vec![0usize; sccs.len()];
    for (s, comp) in sccs.iter().enumerate() {
        let mut wave = 0;
        for &n in comp {
            for &d in &adj[n] {
                let ds = scc_of[d];
                if ds != s {
                    wave = wave.max(scc_wave[ds] + 1);
                }
            }
        }
        scc_wave[s] = wave;
    }
    let mut cycles = Vec::new();
    for (s, comp) in sccs.iter().enumerate() {
        if comp.len() > 1 {
            let mut c = comp.clone();
            c.sort_unstable();
            cycles.push(c);
        }
        for &n in comp {
            units[n].wave = scc_wave[s];
            units[n].tangled = comp.len() > 1;
        }
    }
    cycles.sort_by_key(|c| std::cmp::Reverse(c.len()));

    Graph { units, cycles }
}

/// Iterative Tarjan SCC. Components come out in reverse topological order
/// (a component is emitted after every component it can reach).
fn tarjan(adj: &[Vec<usize>]) -> Vec<Vec<usize>> {
    const UNVISITED: usize = usize::MAX;
    let n = adj.len();
    let mut next_index = 0;
    let mut index = vec![UNVISITED; n];
    let mut low = vec![0usize; n];
    let mut on_stack = vec![false; n];
    let mut stack: Vec<usize> = Vec::new();
    let mut sccs = Vec::new();
    let mut call: Vec<(usize, usize)> = Vec::new();

    for start in 0..n {
        if index[start] != UNVISITED {
            continue;
        }
        index[start] = next_index;
        low[start] = next_index;
        next_index += 1;
        stack.push(start);
        on_stack[start] = true;
        call.push((start, 0));

        while let Some(top) = call.last_mut() {
            let v = top.0;
            if top.1 < adj[v].len() {
                let w = adj[v][top.1];
                top.1 += 1;
                if index[w] == UNVISITED {
                    index[w] = next_index;
                    low[w] = next_index;
                    next_index += 1;
                    stack.push(w);
                    on_stack[w] = true;
                    call.push((w, 0));
                } else if on_stack[w] {
                    low[v] = low[v].min(index[w]);
                }
            } else {
                call.pop();
                if let Some(&(parent, _)) = call.last() {
                    low[parent] = low[parent].min(low[v]);
                }
                if low[v] == index[v] {
                    let mut comp = Vec::new();
                    while let Some(w) = stack.pop() {
                        on_stack[w] = false;
                        comp.push(w);
                        if w == v {
                            break;
                        }
                    }
                    sccs.push(comp);
                }
            }
        }
    }
    sccs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_python_imports() {
        let src = "import os, json as j\nfrom .util import slug, Thing as T\nfrom ..core import (a,\n b)\nfrom pkg.mod import *\n";
        let imps = extract_imports(Lang::Python, src);
        assert!(imps.contains(&RawImport::Py {
            module: "os".into(),
            names: vec![],
            level: 0
        }));
        assert!(imps.contains(&RawImport::Py {
            module: "json".into(),
            names: vec![],
            level: 0
        }));
        assert!(imps.contains(&RawImport::Py {
            module: "util".into(),
            names: vec!["slug".into(), "Thing".into()],
            level: 1
        }));
        assert!(imps.contains(&RawImport::Py {
            module: "pkg.mod".into(),
            names: vec![],
            level: 0
        }));
    }

    #[test]
    fn extracts_js_and_go_imports() {
        let js = "import x from './a.js';\nimport {\n  b,\n} from \"../b\";\nconst c = require('./c');\nexport * from './d';\nimport 'side-effect';";
        let imps = extract_imports(Lang::TypeScript, js);
        for s in ["./a.js", "../b", "./c", "./d", "side-effect"] {
            assert!(imps.contains(&RawImport::Js(s.into())), "missing {s}");
        }
        let go = "package main\nimport (\n\t\"fmt\"\n\tm \"example.com/app/internal/math\"\n)\nimport \"os\"\n";
        let imps = extract_imports(Lang::Go, go);
        assert!(imps.contains(&RawImport::Go("example.com/app/internal/math".into())));
        assert!(imps.contains(&RawImport::Go("os".into())));
    }

    #[test]
    fn builds_waves_and_cycles() {
        let a = vec![RawImport::Include("b.h".into())];
        let b = vec![RawImport::Include("c.h".into())];
        let none: Vec<RawImport> = vec![];
        let x = vec![RawImport::Include("y.h".into())];
        let y = vec![RawImport::Include("x.h".into())];
        let files = vec![
            GraphFile {
                rel: "src/a.c",
                lang: Lang::C,
                code: 10,
                imports: &a,
            },
            GraphFile {
                rel: "src/b.c",
                lang: Lang::C,
                code: 10,
                imports: &b,
            },
            GraphFile {
                rel: "src/b.h",
                lang: Lang::C,
                code: 2,
                imports: &none,
            },
            GraphFile {
                rel: "include/c.h",
                lang: Lang::C,
                code: 2,
                imports: &none,
            },
            GraphFile {
                rel: "src/c.c",
                lang: Lang::C,
                code: 10,
                imports: &none,
            },
            GraphFile {
                rel: "src/x.c",
                lang: Lang::C,
                code: 5,
                imports: &x,
            },
            GraphFile {
                rel: "src/y.c",
                lang: Lang::C,
                code: 5,
                imports: &y,
            },
            GraphFile {
                rel: "src/x.h",
                lang: Lang::C,
                code: 1,
                imports: &none,
            },
            GraphFile {
                rel: "src/y.h",
                lang: Lang::C,
                code: 1,
                imports: &none,
            },
        ];
        let g = build(&files, &[]);
        let wave = |id: &str| g.units.iter().find(|u| u.id == id).unwrap().wave;
        // include/c.h pairs with src/c.c (unique stem), so c is the leaf.
        assert_eq!(wave("src/c"), 0);
        assert_eq!(wave("src/b"), 1);
        assert_eq!(wave("src/a"), 2);
        assert_eq!(g.cycles.len(), 1);
        assert!(g.units.iter().find(|u| u.id == "src/x").unwrap().tangled);
        assert_eq!(g.units.iter().find(|u| u.id == "src/c").unwrap().used_by, 1);
    }

    #[test]
    fn resolves_python_relative_and_absolute() {
        let main = vec![
            RawImport::Py {
                module: "pkg.util".into(),
                names: vec![],
                level: 0,
            },
            RawImport::Py {
                module: "".into(),
                names: vec!["core".into()],
                level: 1,
            },
        ];
        let none: Vec<RawImport> = vec![];
        let files = vec![
            GraphFile {
                rel: "pkg/main.py",
                lang: Lang::Python,
                code: 10,
                imports: &main,
            },
            GraphFile {
                rel: "pkg/util.py",
                lang: Lang::Python,
                code: 10,
                imports: &none,
            },
            GraphFile {
                rel: "pkg/core.py",
                lang: Lang::Python,
                code: 10,
                imports: &none,
            },
            GraphFile {
                rel: "pkg/__init__.py",
                lang: Lang::Python,
                code: 0,
                imports: &none,
            },
        ];
        let g = build(&files, &[]);
        let main = g.units.iter().find(|u| u.id == "pkg/main").unwrap();
        assert_eq!(main.deps.len(), 2);
        assert_eq!(main.wave, 1);
    }

    #[test]
    fn links_jvm_names_that_are_never_imported() {
        let sources = [
            (
                "src/main/java/p/A.java",
                "package p;\nimport x.Skip;\npublic class A { B b; Skip s; o.C c; // D\n  String t = \"D\"; }",
            ),
            (
                "src/main/java/p/B.java",
                "package p;\nimport p.util.*;\nclass B { Helper h; }",
            ),
            ("src/main/java/p/C.java", "package p;\nclass C {}"),
            ("src/main/java/p/D.java", "package p;\nclass D {}"),
            ("src/main/java/p/Skip.java", "package p;\nclass Skip {}"),
            (
                "src/main/java/p/util/Helper.java",
                "package p.util;\npublic class Helper {}",
            ),
            (
                "src/test/java/p/ATest.java",
                "package p;\nclass ATest { A a; }",
            ),
        ];
        let imports: Vec<_> = sources
            .iter()
            .map(|(_, s)| extract_imports(Lang::Java, s))
            .collect();
        let files: Vec<GraphFile> = sources
            .iter()
            .zip(&imports)
            .map(|((rel, _), imports)| GraphFile {
                rel,
                lang: Lang::Java,
                code: 1,
                imports,
            })
            .collect();
        let g = build(&files, &[]);
        let deps = |name: &str| -> Vec<&str> {
            let u = g.units.iter().find(|u| u.id.ends_with(name)).unwrap();
            u.deps.iter().map(|&d| file_name(&g.units[d].id)).collect()
        };
        assert_eq!(deps("p/A"), ["B"]);
        assert_eq!(deps("p/B"), ["Helper"]);
        assert_eq!(deps("p/ATest"), ["A"]);
    }

    #[test]
    fn normalizes_paths() {
        assert_eq!(normalize_path("src/./a/../b.h"), "src/b.h");
        assert_eq!(strip_ext("src/a.test.ts"), "src/a.test");
        assert_eq!(strip_ext(".bashrc"), ".bashrc");
    }
}
