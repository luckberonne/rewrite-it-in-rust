//! `cargo riir scan`: inventory a codebase and decide what to port first.

use crate::cratemap;
use crate::deps::{self, DepHit};
use crate::graph::{self, GraphFile, RawImport, Unresolved};
use crate::lang::{self, Family, Lang};
use crate::verdict::{self, Verdict};
use anyhow::{Context, Result};
use regex::Regex;
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;
use std::sync::LazyLock;

/// Directories that are almost always vendored or generated.
const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    "vendor",
    "third_party",
    "third-party",
    "thirdparty",
    "external",
    "venv",
    "__pycache__",
    "dist",
    "build",
    "out",
    "obj",
    "Pods",
    "site-packages",
    "bower_components",
    "coverage",
    "_build",
    "cmake-build-debug",
    "cmake-build-release",
];

/// Names in `SKIP_DIRS` that real source packages also use.
const AMBIGUOUS_SKIP_DIRS: &[&str] = &["build", "out", "obj", "dist", "coverage", "external"];

/// Is this directory build output or vendored code, going by its name and contents?
fn is_skipped_dir(path: &Path, name: &str, root: &Path) -> bool {
    if !SKIP_DIRS.contains(&name) {
        return false;
    }
    // A Java or Kotlin package called `target` or `vendor` is not build output.
    let in_package = path.strip_prefix(root).is_ok_and(|rel| {
        let file = format!("{}/_", rel.to_string_lossy().replace('\\', "/"));
        lang::layout_depth(&file) + 1 < file.split('/').count()
    });
    if in_package {
        return false;
    }
    // A Python package, or anything below `src/`, is source code whatever it is called,
    // unless it is the output folder of the JavaScript package next to it.
    let beside_package_json = path
        .parent()
        .is_some_and(|p| p.join("package.json").exists());
    let is_source = AMBIGUOUS_SKIP_DIRS.contains(&name)
        && (path.join("__init__.py").exists()
            || !beside_package_json
                && path
                    .strip_prefix(root)
                    .is_ok_and(|rel| rel.components().any(|c| c.as_os_str() == "src")));
    !is_source
}

/// Manifests here describe docs, examples, tests or internal tooling, not the product.
fn is_tooling_manifest(rel: &str) -> bool {
    let tooling_dir = rel.rsplit_once('/').is_some_and(|(dir, _)| {
        dir.split('/')
            .any(|s| matches!(s, "hack" | "tools" | "scripts"))
    });
    // `utils/` is often product code, but a requirements file in it is for a helper.
    let helper_requirements = rel.ends_with(".txt")
        && rel
            .rsplit_once('/')
            .is_some_and(|(dir, _)| dir.split('/').any(|s| s == "utils"));
    tooling_dir || helper_requirements || is_aux_path(rel) || lang::is_test_path(rel)
}

const MAX_FILE_BYTES: u64 = 1_500_000;

/// Docs, examples and demos are not part of the product: keep them out of the port order.
const AUX_DIRS: &[&str] = &[
    "docs",
    "doc",
    "examples",
    "example",
    "samples",
    "sample",
    "demo",
    "demos",
    "benchmarks",
    "benchmark",
    "bench",
    "fixtures",
    "fuzz",
    "fuzzing",
];

/// Build scripts and tool configuration: part of the project, but nothing to port.
fn is_build_config(root: &Path, rel: &str) -> bool {
    let (dir, file) = rel.rsplit_once('/').unwrap_or(("", rel));
    if matches!(
        file,
        "build.gradle.kts" | "settings.gradle.kts" | "setup.py" | "gulpfile.js" | "Gruntfile.js"
    ) || file.ends_with(".gradle")
        || file.ends_with(".gradle.kts")
    {
        return true;
    }
    // `vite.config.ts` next to package.json, not `src/app/app.config.ts`.
    let tool_config = [
        ".config.js",
        ".config.ts",
        ".config.mjs",
        ".config.cjs",
        ".config.mts",
    ]
    .iter()
    .any(|e| file.ends_with(e));
    tool_config
        && (!dir.split('/').any(|s| s == "src") || root.join(dir).join("package.json").exists())
}

/// Code written by a generator: rewrite the generator's input, not its output.
fn is_generated(rel: &str, content: &str) -> bool {
    let file = rel.rsplit('/').next().unwrap_or(rel);
    if [
        ".Designer.cs",
        ".g.cs",
        ".g.i.cs",
        "ModelSnapshot.cs",
        ".pb.go",
        ".pb.cc",
        ".pb.h",
        "_pb2.py",
        "_pb2_grpc.py",
        ".g.dart",
        ".min.js",
    ]
    .iter()
    .any(|suffix| file.ends_with(suffix))
    {
        return true;
    }
    // The usual markers, only when they sit in a comment at the top of the file.
    let header: Vec<String> = content
        .lines()
        .take(10)
        .map(str::trim_start)
        .filter(|line| {
            ["//", "#", "/*", "*", "<!--", "--"]
                .iter()
                .any(|c| line.starts_with(c))
        })
        .map(str::to_ascii_lowercase)
        .collect();
    let says = |marker: &str| header.iter().any(|line| line.contains(marker));
    says("<auto-generated")
        || says("@generated")
        // "Code generated by protoc… DO NOT EDIT", "Generated by orval. Do not edit".
        || (says("generated by") || says("code generated")) && says("do not edit")
}

/// Syntax a C compiler would reject, at the start of a line.
static CPP_ONLY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^\s*(?:namespace\s+[\w:]*\s*\{|template\s*<|class\s+\w+[^;\n]*$|(?:public|private|protected):)",
    )
    .unwrap()
});

fn is_shader(content: &str) -> bool {
    [
        "#version",
        "gl_FragColor",
        "gl_Position",
        "precision mediump",
        "precision highp",
    ]
    .iter()
    .any(|marker| content.contains(marker))
}

/// Qt Linguist translations share the `.ts` extension with TypeScript; they are XML.
fn is_qt_translation(content: &str) -> bool {
    let t = content.trim_start();
    t.starts_with("<?xml")
        || t.starts_with("<!DOCTYPE TS")
        || t.starts_with("<TS ")
        || t.starts_with("<TS>")
}

fn is_aux_path(rel: &str) -> bool {
    let mut segments: Vec<&str> = rel.split('/').collect();
    segments.pop();
    segments
        .iter()
        .take(lang::layout_depth(rel))
        .any(|s| AUX_DIRS.contains(&s.to_ascii_lowercase().as_str()))
}

#[derive(Debug, Clone, Default)]
pub struct ScanOptions {
    /// Also walk vendored/generated directories (node_modules, vendor, build…).
    pub all_dirs: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct LangStat {
    pub language: String,
    #[serde(skip)]
    pub lang: Lang,
    pub files: usize,
    /// Non-blank, non-comment lines outside tests.
    pub code: usize,
    pub test_code: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Dependency {
    pub name: String,
    pub ecosystem: String,
    pub source: String,
    pub declared: bool,
    /// Only needed for development (tests, docs, linting).
    pub dev: bool,
    pub mapped: bool,
    pub crates: Vec<String>,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct Unit {
    pub id: String,
    pub language: String,
    pub files: Vec<String>,
    pub code: usize,
    pub depends_on: Vec<String>,
    pub used_by: usize,
    pub wave: usize,
    pub tangled: bool,
    pub score: i32,
    pub reasons: Vec<String>,
    /// Units it only takes types from. They do not count for the wave, but a port needs them.
    pub types_from: Vec<String>,
    /// Imports of vendored code: a port needs a crate for them, or to port them too.
    pub vendored: Vec<String>,
    /// Imports that may lead to internal units missing from `depends_on`.
    pub unresolved: Vec<Unresolved>,
    /// Nothing is unresolved here nor in the units below, so the wave is right.
    pub certain: bool,
}

/// Imports that could not be followed, over the whole graph.
#[derive(Debug, Clone, Serialize, Default)]
pub struct UnresolvedCount {
    pub imports: usize,
    /// Units with at least one of them.
    pub units: usize,
    /// Units in wave 0 that may depend on something internal after all.
    pub leaves: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct NotAnalyzed {
    pub language: String,
    pub files: usize,
    pub code: usize,
}

#[derive(Debug, Clone, Serialize, Default)]
pub struct Signals {
    pub gui_dependencies: Vec<String>,
    pub ui_files: usize,
    pub has_cargo_toml: bool,
    pub go_modules: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ScanReport {
    pub tool: String,
    pub root: String,
    pub project: String,
    pub files: usize,
    pub total_code: usize,
    pub test_code: usize,
    pub languages: Vec<LangStat>,
    pub build_systems: Vec<String>,
    pub dependencies: Vec<Dependency>,
    pub units: Vec<Unit>,
    pub cycles: Vec<Vec<String>>,
    pub unresolved: UnresolvedCount,
    pub not_analyzed: Vec<NotAnalyzed>,
    /// Generated source files left out of every count.
    pub generated_files: usize,
    pub signals: Signals,
    pub verdict: Verdict,
}

impl ScanReport {
    /// Units to port first, in plan order: never part of a cycle, and never waiting on one,
    /// even through other units. Ranking a later wave ahead of an unbroken cycle it depends on
    /// would suggest porting code whose dependencies can't be ported yet. Units whose imports were
    /// not all followed go last: they may be waiting on something nobody sees.
    pub fn first_targets(&self, n: usize) -> Vec<&Unit> {
        // Units come in wave order, and a unit outside a cycle only depends on lower waves,
        // so one pass sees every dependency before the units that need it.
        let mut blocked: HashSet<&str> = HashSet::new();
        let mut out = Vec::new();
        for u in &self.units {
            if u.tangled || u.depends_on.iter().any(|d| blocked.contains(d.as_str())) {
                blocked.insert(&u.id);
            } else {
                out.push(u);
            }
        }
        out.sort_by_key(|u| !u.certain);
        out.truncate(n);
        out
    }

    /// One sentence about the imports that could not be followed, if there are any.
    pub fn unresolved_warning(&self) -> Option<String> {
        let UnresolvedCount {
            imports,
            units,
            leaves,
        } = self.unresolved;
        let plural = |n: usize| if n == 1 { "" } else { "s" };
        let doubt = match leaves {
            0 => "the modules above them may depend on more than it shows".to_string(),
            1 => "1 module of wave 0 may not be a leaf".to_string(),
            n => format!("{n} modules of wave 0 may not be leaves"),
        };
        (imports > 0).then(|| {
            format!(
                "{imports} import{} in {units} module{} {verb} missing from the graph: {doubt}.",
                plural(imports),
                plural(units),
                verb = if imports == 1 { "is" } else { "are" },
            )
        })
    }

    pub fn dominant(&self) -> Option<&LangStat> {
        self.languages
            .iter()
            .filter(|l| l.lang != Lang::Rust)
            .max_by_key(|l| l.code)
    }

    /// Runtime dependencies declared in manifests (dev-only ones excluded).
    pub fn runtime_deps(&self) -> impl Iterator<Item = &Dependency> {
        self.dependencies.iter().filter(|d| d.declared && !d.dev)
    }
}

struct FileRec {
    /// A `.h` file that only a C++ compiler would accept.
    cpp_header: bool,
    rel: String,
    lang: Lang,
    code: usize,
    is_test: bool,
    imports: Vec<RawImport>,
}

/// Count lines that are neither blank nor only comments.
pub fn count_code(lang: Lang, content: &str) -> usize {
    let prefixes = lang.comment_prefixes();
    if prefixes.contains(&"/*") {
        let backtick_strings = matches!(lang, Lang::Go | Lang::JavaScript | Lang::TypeScript);
        return count_c_like(content, backtick_strings);
    }
    content
        .lines()
        .filter(|line| {
            let t = line.trim();
            !t.is_empty()
                && !prefixes
                    .iter()
                    .any(|p| t.starts_with(p) && (*p != "*" || t == "*"))
        })
        .count()
}

/// `//` and `/* */`: a line counts when something other than a comment is left on it. Strings are
/// skipped, so a `"src/*"` does not open a comment.
fn count_c_like(content: &str, backtick_strings: bool) -> usize {
    let mut count = 0;
    let mut in_block = false;
    // Lines inside a block that is still open: code after all if it never closes, which means
    // what looked like `/*` was something else.
    let mut pending = 0;
    // What closes the multi-line string we are in.
    let mut string_end: Option<&str> = None;
    for line in content.lines() {
        let mut rest = line.trim();
        if rest.is_empty() {
            continue;
        }
        let was_in_block = in_block;
        let mut code = false;
        while !rest.is_empty() {
            if in_block {
                let Some(end) = rest.find("*/") else { break };
                in_block = false;
                pending = 0;
                rest = &rest[end + 2..];
            } else if let Some(end) = string_end {
                code = true;
                let Some(at) = rest.find(end) else { break };
                string_end = None;
                rest = &rest[at + end.len()..];
            } else if rest.starts_with("//") {
                break;
            } else if let Some(after) = rest.strip_prefix("/*") {
                in_block = true;
                rest = after;
            } else if let Some(after) = rest.strip_prefix("\"\"\"") {
                code = true;
                string_end = Some("\"\"\"");
                rest = after;
            } else {
                let mut chars = rest.chars();
                let c = chars.next().unwrap_or_default();
                code |= !c.is_whitespace();
                match c {
                    // `/\/*$/`: an escape outside a string is a regex literal's.
                    '\\' => {
                        chars.next();
                    }
                    '"' | '\'' | '`' => match closing_quote(chars.as_str(), c) {
                        Some(at) => chars = chars.as_str()[at + 1..].chars(),
                        None if c == '`' && backtick_strings => string_end = Some("`"),
                        // A lifetime, a digit separator or an apostrophe: not a string.
                        None => {}
                    },
                    _ => {}
                }
                rest = chars.as_str();
            }
        }
        if code {
            count += 1;
        } else if was_in_block && in_block {
            pending += 1;
        }
    }
    count + if in_block { pending } else { 0 }
}

/// Where the next unescaped `quote` is.
fn closing_quote(s: &str, quote: char) -> Option<usize> {
    let mut escaped = false;
    for (i, c) in s.char_indices() {
        if c == quote && !escaped {
            return Some(i);
        }
        escaped = c == '\\' && !escaped;
    }
    None
}

const GUI_NAMES: &[&str] = &[
    "tkinter",
    "pyqt5",
    "pyqt6",
    "pyside2",
    "pyside6",
    "wxpython",
    "kivy",
    "react",
    "react-dom",
    "vue",
    "svelte",
    "@angular/core",
    "solid-js",
    "preact",
    "next",
    "nuxt",
    "electron",
    "javafx",
    "javafx-controls",
    "avalonia",
    "microsoft-maui-controls",
    "qt",
    "qt5",
    "qt6",
    "qtwidgets",
    "qtgui",
    "qtquick",
    "qapplication",
    "qwidget",
    "qmainwindow",
    "gtk",
    "gtk3",
    "gtk4",
    "imgui",
];

const UI_EXTS: &[&str] = &[
    "ui",
    "qml",
    "xaml",
    "axaml",
    "storyboard",
    "xib",
    "vue",
    "svelte",
    "tsx",
    "jsx",
];

const PARSER_WORDS: &[&str] = &[
    "pars", "decod", "encod", "codec", "lexer", "token", "serial", "protocol", "json", "xml",
    "csv", "yaml", "image", "png", "jpeg", "compress", "zip", "inflate", "base64", "utf8",
    "unicode", "packet", "crypto", "hash", "checksum", "crc", "url",
];

const UI_WORDS: &[&str] = &[
    "view",
    "widget",
    "dialog",
    "window",
    "screen",
    "page",
    "component",
    "layout",
];

const ENTRY_STEMS: &[&str] = &[
    "main",
    "app",
    "index",
    "__main__",
    "cli",
    "server",
    "program",
    "application",
    "manage",
    "wsgi",
    "asgi",
];

pub fn scan(root: &Path, opts: &ScanOptions) -> Result<ScanReport> {
    let root = root
        .canonicalize()
        .with_context(|| format!("cannot open {}", root.display()))?;
    let project = root
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_else(|| "project".to_string());

    let mut builder = ignore::WalkBuilder::new(&root);
    builder
        .hidden(true)
        .require_git(false)
        .follow_links(false)
        .parents(false);
    if !opts.all_dirs {
        let base = root.clone();
        builder.filter_entry(move |e| {
            let is_dir = e.file_type().is_some_and(|t| t.is_dir());
            !(is_dir && is_skipped_dir(e.path(), &e.file_name().to_string_lossy(), &base))
        });
    }

    let mut files: Vec<FileRec> = Vec::new();
    let mut hits: Vec<DepHit> = Vec::new();
    // Names this repository publishes: depending on them is not third-party.
    let mut own_packages: Vec<(&'static str, String)> = Vec::new();
    let mut generated_files = 0usize;
    let mut build_systems: BTreeSet<String> = BTreeSet::new();
    let mut modules = graph::Project::new(&root);
    let mut ui_files = 0usize;
    let mut has_cargo_toml = false;

    for entry in builder.build().flatten() {
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let path = entry.path();
        let Ok(rel_path) = path.strip_prefix(&root) else {
            continue;
        };
        let rel = rel_path.to_string_lossy().replace('\\', "/");
        let name = entry.file_name().to_string_lossy().to_string();
        // Before the size limit: a build file counts however big it is.
        if let Some(bs) = deps::build_system(&name) {
            build_systems.insert(bs.to_string());
        }
        if entry.metadata().map(|m| m.len()).unwrap_or(0) > MAX_FILE_BYTES {
            continue;
        }
        if name == "Cargo.toml" {
            has_cargo_toml = true;
        }
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| UI_EXTS.contains(&e))
        {
            ui_files += 1;
        }

        let lang = Lang::from_path(path);
        let manifest = deps::is_manifest(&name);
        if lang.is_none() && !manifest {
            continue;
        }
        let Ok(bytes) = std::fs::read(path) else {
            continue;
        };
        if bytes.iter().take(8000).any(|&b| b == 0) {
            continue;
        }
        let content = String::from_utf8_lossy(&bytes);
        let content = content.strip_prefix('\u{feff}').unwrap_or(&content);

        if manifest {
            if let Some(own) = deps::own_package(&name, content) {
                own_packages.push(own);
            }
            hits.extend(
                deps::parse_manifest(&rel, &name, content)
                    .into_iter()
                    .map(|mut d| {
                        d.dev |= is_tooling_manifest(&rel);
                        d
                    }),
            );
            modules.add_manifest(&rel, content);
        }
        if let Some(lang) = lang {
            if !opts.all_dirs && is_generated(&rel, content) {
                generated_files += 1;
                if lang == Lang::Go && !lang::is_test_path(&rel) {
                    // Nothing to port, but the package it belongs to needs what it imports.
                    modules.add_generated(&rel, graph::extract_imports(lang, &rel, content));
                }
                continue;
            }
            // `.fs` is also what people call fragment shaders.
            if lang == Lang::FSharp && is_shader(content) {
                continue;
            }
            if lang == Lang::TypeScript && is_qt_translation(content) {
                continue;
            }
            files.push(FileRec {
                cpp_header: lang == Lang::C && rel.ends_with(".h") && CPP_ONLY.is_match(content),
                code: count_code(lang, content),
                is_test: lang::is_test_path(&rel),
                imports: graph::extract_imports(lang, &rel, content),
                rel,
                lang,
            });
        }
    }
    files.sort_by(|a, b| a.rel.cmp(&b.rel));

    // A codebase with C++ and no .c files: its .h headers are C++.
    let has_c_sources = files
        .iter()
        .any(|f| f.lang == Lang::C && !f.rel.ends_with(".h"));
    let has_cpp = files.iter().any(|f| f.lang == Lang::Cpp);
    if has_cpp {
        for f in files.iter_mut().filter(|f| f.lang == Lang::C) {
            if !has_c_sources || f.cpp_header {
                f.lang = Lang::Cpp;
            }
        }
    }

    // Language statistics.
    let mut stats: BTreeMap<Lang, LangStat> = BTreeMap::new();
    for f in &files {
        let s = stats.entry(f.lang).or_insert_with(|| LangStat {
            language: f.lang.name().to_string(),
            lang: f.lang,
            files: 0,
            code: 0,
            test_code: 0,
        });
        s.files += 1;
        if f.is_test {
            s.test_code += f.code;
        } else {
            s.code += f.code;
        }
    }
    let mut languages: Vec<LangStat> = stats.into_values().collect();
    languages.sort_by_key(|l| std::cmp::Reverse(l.code + l.test_code));
    let total_code: usize = languages.iter().map(|l| l.code).sum();
    let test_code: usize = languages.iter().map(|l| l.test_code).sum();

    // Dependencies guessed from imports/includes (only kept when we know a mapping).
    let internal_py: HashSet<&str> = files
        .iter()
        .filter(|f| f.lang == Lang::Python)
        .flat_map(|f| graph::strip_ext(&f.rel).split('/'))
        .collect();
    for f in &files {
        for imp in &f.imports {
            match imp {
                RawImport::SysInclude(inc) => {
                    if let Some(key) = deps::include_keys(inc)
                        .into_iter()
                        .find(|k| cratemap::map().lookup("c", k).is_some())
                    {
                        hits.push(DepHit {
                            ecosystem: "c",
                            name: key,
                            source: format!("#include <{inc}>"),
                            declared: false,
                            dev: false,
                        });
                    }
                }
                RawImport::Py {
                    module, level: 0, ..
                } => {
                    let top = module.split('.').next().unwrap_or(module);
                    if !internal_py.contains(top) && cratemap::map().lookup("python", top).is_some()
                    {
                        hits.push(DepHit {
                            ecosystem: "python",
                            name: top.to_string(),
                            source: "import".to_string(),
                            declared: false,
                            dev: false,
                        });
                    }
                }
                RawImport::Go(path) => {
                    let internal = modules
                        .go_modules()
                        .any(|m| path == m || path.starts_with(&format!("{m}/")));
                    if !internal && cratemap::map().lookup("go", path).is_some() {
                        hits.push(DepHit {
                            ecosystem: "go",
                            name: path.clone(),
                            source: "import".to_string(),
                            declared: false,
                            dev: false,
                        });
                    }
                }
                _ => {}
            }
        }
    }
    // A Gemfile in a project that is not Ruby only holds its release tools.
    let ruby: usize = files
        .iter()
        .filter(|f| f.lang == Lang::Ruby && !f.is_test)
        .map(|f| f.code)
        .sum();
    let all: usize = files.iter().filter(|f| !f.is_test).map(|f| f.code).sum();
    if own_packages.iter().all(|(eco, _)| *eco != "ruby") && ruby * 10 < all {
        for h in hits.iter_mut().filter(|h| h.source.ends_with("Gemfile")) {
            h.dev = true;
        }
    }
    // Packages of one repository depend on each other: those are not third-party.
    hits.retain(|h| {
        !own_packages
            .iter()
            .any(|(eco, own)| *eco == h.ecosystem && *own == h.name)
    });
    let dependencies = dedupe_deps(hits);

    let mut gui_dependencies: Vec<String> = dependencies
        .iter()
        .filter(|d| !d.dev && GUI_NAMES.contains(&cratemap::normalize(&d.name).as_str()))
        .map(|d| d.name.clone())
        .collect();
    gui_dependencies.dedup();

    for d in dependencies.iter().filter(|d| d.declared) {
        modules.add_library(&d.ecosystem, &d.name);
    }

    // Import graph over non-test sources of supported languages.
    let graph_files: Vec<GraphFile> = files
        .iter()
        .filter(|f| {
            !f.is_test
                && !is_aux_path(&f.rel)
                && !is_build_config(&root, &f.rel)
                && f.lang.graph_supported()
        })
        .map(|f| GraphFile {
            rel: &f.rel,
            lang: f.lang,
            code: f.code,
            imports: &f.imports,
        })
        .collect();
    let g = graph::build(&graph_files, &modules);
    let mut units: Vec<Unit> = g
        .units
        .iter()
        .map(|u| {
            let (score, reasons) = score_unit(u, &g.units);
            Unit {
                id: u.id.clone(),
                language: u.lang.name().to_string(),
                files: u.files.clone(),
                code: u.code,
                depends_on: u.deps.iter().map(|&d| g.units[d].id.clone()).collect(),
                used_by: u.used_by,
                wave: u.wave,
                tangled: u.tangled,
                score,
                reasons,
                types_from: u.types.iter().map(|&t| g.units[t].id.clone()).collect(),
                vendored: u.vendored.clone(),
                unresolved: u.unresolved.clone(),
                certain: u.certain,
            }
        })
        .collect();
    let unresolved = UnresolvedCount {
        imports: units.iter().map(|u| u.unresolved.len()).sum(),
        units: units.iter().filter(|u| !u.unresolved.is_empty()).count(),
        leaves: units.iter().filter(|u| u.wave == 0 && !u.certain).count(),
    };
    units.sort_by(|a, b| {
        a.wave
            .cmp(&b.wave)
            .then(b.certain.cmp(&a.certain))
            .then(b.score.cmp(&a.score))
            .then(a.code.cmp(&b.code))
            .then(a.id.cmp(&b.id))
    });
    let cycles: Vec<Vec<String>> = g
        .cycles
        .iter()
        .map(|c| c.iter().map(|&i| g.units[i].id.clone()).collect())
        .collect();

    let mut not_analyzed_map: BTreeMap<Lang, (usize, usize)> = BTreeMap::new();
    for f in files
        .iter()
        .filter(|f| !f.is_test && !f.lang.graph_supported() && f.lang != Lang::Rust)
    {
        let e = not_analyzed_map.entry(f.lang).or_default();
        e.0 += 1;
        e.1 += f.code;
    }
    let not_analyzed = not_analyzed_map
        .into_iter()
        .map(|(l, (files, code))| NotAnalyzed {
            language: l.name().to_string(),
            files,
            code,
        })
        .collect();

    let declared: Vec<&Dependency> = dependencies
        .iter()
        .filter(|d| d.declared && !d.dev)
        .collect();
    let lang_code: Vec<(Lang, usize)> = languages.iter().map(|l| (l.lang, l.code)).collect();
    let verdict = verdict::evaluate(&verdict::Inputs {
        languages: &lang_code,
        total_code,
        test_code,
        declared_deps: declared.len(),
        mapped_deps: declared.iter().filter(|d| d.mapped).count(),
        gui: &gui_dependencies,
        ui_files,
        units: units.len(),
        tangled_units: units.iter().filter(|u| u.tangled).count(),
    });

    Ok(ScanReport {
        tool: format!("cargo-riir {}", env!("CARGO_PKG_VERSION")),
        root: root.display().to_string(),
        project,
        files: files.len(),
        total_code,
        test_code,
        languages,
        build_systems: build_systems.into_iter().collect(),
        dependencies,
        units,
        cycles,
        unresolved,
        not_analyzed,
        generated_files,
        signals: Signals {
            gui_dependencies,
            ui_files,
            has_cargo_toml,
            go_modules: modules.go_modules().map(String::from).collect(),
        },
        verdict,
    })
}

fn dedupe_deps(mut hits: Vec<DepHit>) -> Vec<Dependency> {
    // Declared (manifest) hits win over guesses.
    hits.sort_by_key(|h| (!h.declared, h.dev));
    let map = cratemap::map();
    // Declared packages count once per name: `requests` and `httpx` share a crate-map row but are
    // two dependencies. A guess from an import only adds something when no package already
    // covers that row (`import bs4` next to a declared `beautifulsoup4`).
    let mut names: HashSet<(&str, String)> = HashSet::new();
    let mut rows: HashSet<(&str, usize)> = HashSet::new();
    let mut out = Vec::new();
    for h in hits {
        let idx = map.lookup_index(h.ecosystem, &h.name);
        if idx.is_none() && !h.declared {
            continue;
        }
        let name = (h.ecosystem, cratemap::normalize(&h.name));
        if names.contains(&name)
            || (!h.declared && idx.is_some_and(|i| rows.contains(&(h.ecosystem, i))))
        {
            continue;
        }
        names.insert(name);
        if let Some(i) = idx {
            rows.insert((h.ecosystem, i));
        }
        let entry = idx.map(|i| &map.entries()[i]);
        out.push(Dependency {
            name: h.name,
            ecosystem: h.ecosystem.to_string(),
            source: h.source,
            declared: h.declared,
            dev: h.dev,
            mapped: entry.is_some(),
            crates: entry.map(|e| e.crates.clone()).unwrap_or_default(),
            note: entry.map(|e| e.note.clone()).unwrap_or_default(),
        });
    }
    out.sort_by(|a, b| {
        b.declared
            .cmp(&a.declared)
            .then(a.dev.cmp(&b.dev))
            .then(a.ecosystem.cmp(&b.ecosystem))
            .then(a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

/// `a`, `b` and 3 more
fn a_few<'a>(names: impl ExactSizeIterator<Item = &'a str>) -> String {
    const SHOWN: usize = 2;
    let more = names.len().saturating_sub(SHOWN);
    let shown: Vec<String> = names.take(SHOWN).map(|n| format!("`{n}`")).collect();
    match (more, shown.as_slice()) {
        (0, [a, b]) => format!("{a} and {b}"),
        (0, _) => shown.join(", "),
        _ => format!("{} and {more} more", shown.join(", ")),
    }
}

/// Why a unit is where it is in the port order.
fn position(u: &graph::UnitNode, units: &[graph::UnitNode]) -> Option<String> {
    if u.tangled {
        return Some("in a dependency cycle: cut the cycle before porting".to_string());
    }
    if let Some(first) = u.unresolved.first() {
        let imports = a_few(u.unresolved.iter().map(|i| i.import.as_str()));
        if u.unresolved.iter().all(|i| i.reason == graph::INSIDE) {
            return Some(if u.wave == 0 {
                format!("loads alone, but its functions import {imports}")
            } else {
                format!("its functions also import {imports}")
            });
        }
        let doubt = if u.wave == 0 {
            "not certain to be a leaf"
        } else {
            "may depend on more than the plan shows"
        };
        let same = u.unresolved.iter().all(|i| i.reason == first.reason);
        let reason = if same {
            first.reason
        } else {
            "could not be followed"
        };
        return Some(format!("{doubt}: {imports} ({reason})"));
    }
    if u.wave > 0 {
        return None;
    }
    let types = a_few(u.types.iter().map(|&t| units[t].id.as_str()));
    let vendored = a_few(u.vendored.iter().map(String::as_str));
    Some(match (u.types.is_empty(), u.vendored.is_empty()) {
        // A Ruby mixin calls methods that nothing in its file says where to find.
        (true, true) if u.lang == Lang::Ruby => {
            "leaf: names nothing internal (methods from other files are not checked)".to_string()
        }
        (true, true) => "leaf: depends on nothing internal".to_string(),
        (false, true) => format!("leaf at run time: only uses types of {types}"),
        (true, false) => format!("leaf, but it uses vendored code: {vendored}"),
        (false, false) => {
            format!("leaf at run time: uses types of {types}, and vendored code: {vendored}")
        }
    })
}

fn score_unit(u: &graph::UnitNode, units: &[graph::UnitNode]) -> (i32, Vec<String>) {
    let mut score = 100 - 10 * u.wave as i32;
    let mut reasons = Vec::from_iter(position(u, units));
    if u.tangled {
        score -= 40;
    }
    match u.code {
        0..=29 => reasons.push("tiny: perfect to wire Rust into the build".to_string()),
        30..=600 => {
            score += 10;
            reasons.push("small enough for one reviewable PR".to_string());
        }
        601..=1500 => {}
        _ => {
            score -= 15;
            reasons.push("large: port it function by function".to_string());
        }
    }
    if u.used_by > 0 {
        score += (u.used_by.min(10) * 2) as i32;
        reasons.push(format!(
            "used by {} module{}",
            u.used_by,
            if u.used_by == 1 { "" } else { "s" }
        ));
    }
    let header_only = u.files.iter().all(|f| {
        matches!(
            f.rsplit('.').next(),
            Some("h" | "hpp" | "hh" | "hxx" | "inl")
        )
    });
    if header_only {
        score -= 40;
        reasons.insert(0, "header only: little to port on its own".to_string());
    }
    let id = u.id.to_lowercase();
    // Go units are packages ("pkg/parser/*.go"): use the package directory name.
    let base = id.strip_suffix("/*.go").unwrap_or(&id);
    let stem = base.rsplit('/').next().unwrap_or(base);
    if PARSER_WORDS.iter().any(|w| stem.contains(w)) {
        if u.lang.family() == Family::MemoryUnsafe {
            score += 15;
            reasons.push("parses or decodes input: where memory safety pays most".to_string());
        } else {
            score += 5;
            reasons.push("parsing/encoding logic: usually pure and easy to test".to_string());
        }
    }
    let ui_ext = u.files.iter().any(|f| {
        f.rsplit('.')
            .next()
            .is_some_and(|e| matches!(e, "tsx" | "jsx" | "vue" | "svelte"))
    });
    let ui_dir = id.split('/').any(|seg| {
        matches!(
            seg,
            "ui" | "gui" | "views" | "widgets" | "components" | "screens" | "pages" | "frontend"
        )
    });
    if ui_ext || ui_dir || UI_WORDS.iter().any(|w| stem.contains(w)) {
        score -= 20;
        reasons.push("UI code: port it last (or never)".to_string());
    }
    if ENTRY_STEMS.contains(&stem) {
        score -= 10;
        reasons.push("entry point: cut it over last".to_string());
    }
    (score, reasons)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_code_lines() {
        let c =
            "// header\n#include <stdio.h>\n\n/* block\n * more\n */\nint main() {\n  *p = 1;\n}\n";
        assert_eq!(count_code(Lang::C, c), 4);
        let py = "# comment\nimport os\n\nx = 1  # trailing\n";
        assert_eq!(count_code(Lang::Python, py), 2);
    }

    #[test]
    fn block_comments_are_not_code() {
        let c =
            "/*\n  no leading stars\n\n*/\nint a; /* tail\n more */\n/* x */ int b;\n  * p = 1;\n";
        assert_eq!(count_code(Lang::C, c), 3);
        // Comment markers inside strings, chars and regex literals are not comments.
        let js =
            "const a = \"src/*\";\nconst b = '//x /*';\ns.replace(/\\/*$/, \"\");\nconst c = 1;\n";
        assert_eq!(count_code(Lang::JavaScript, js), 4);
        let template = "const q = `\n  src/*\n`;\n/* real\n*/\nrun(q);\n";
        assert_eq!(count_code(Lang::TypeScript, template), 4);
        let java = "String s = \"\"\"\n  a/*\n  \"\"\";\n/* c */\n";
        assert_eq!(count_code(Lang::Java, java), 3);
        let rust = "fn f<'a>(x: &'a str) {} /*\n*/\nlet y = 1;\n";
        assert_eq!(count_code(Lang::Rust, rust), 2);
        // A block that never closes was not a comment.
        assert_eq!(count_code(Lang::C, "x();\nglob(src/*);\ny();\nz();\n"), 4);
    }

    #[test]
    fn declared_dependencies_count_once_per_name() {
        let hit = |name: &str, declared: bool| DepHit {
            ecosystem: "python",
            name: name.to_string(),
            source: "requirements.txt".to_string(),
            declared,
            dev: false,
        };
        let deps = dedupe_deps(vec![
            hit("requests", true),
            hit("httpx", true),
            hit("urllib3", true),
            hit("Requests", true),
            hit("beautifulsoup4", true),
            hit("bs4", false),
            hit("aiohttp", false),
        ]);
        let names: Vec<&str> = deps.iter().map(|d| d.name.as_str()).collect();
        assert_eq!(names, ["beautifulsoup4", "httpx", "requests", "urllib3"]);
    }

    #[test]
    fn zig_projects_are_scanned_and_named() {
        let dir = std::env::temp_dir().join(format!("riir-zig-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("build.zig"), "// build\n").unwrap();
        std::fs::write(dir.join("main.zig"), "// entry\npub fn main() void {}\n").unwrap();
        let report = scan(&dir, &ScanOptions { all_dirs: false }).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(report.languages[0].lang, Lang::Zig);
        assert_eq!(report.build_systems, ["Zig build"]);
        let pros = report.verdict.pros.join("\n");
        assert!(pros.contains("of the code is Zig:"), "{pros}");
    }

    #[test]
    fn qt_translations_are_not_typescript() {
        let dir = std::env::temp_dir().join(format!("riir-qt-ts-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("locale")).unwrap();
        let xml = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE TS>\n<TS version=\"2.1\">\n<context><name>A</name></context>\n</TS>\n";
        std::fs::write(dir.join("locale/app_es.ts"), xml).unwrap();
        std::fs::write(
            dir.join("locale/app_am.ts"),
            "<TS version=\"2.1\" language=\"am\">\n</TS>\n",
        )
        .unwrap();
        std::fs::write(dir.join("main.ts"), "export const x = 1;\n").unwrap();
        let report = scan(&dir, &ScanOptions { all_dirs: false }).unwrap();
        std::fs::remove_dir_all(&dir).unwrap();
        let ts = report
            .languages
            .iter()
            .find(|l| l.lang == Lang::TypeScript)
            .unwrap();
        assert_eq!((ts.files, ts.code), (1, 1));
    }
}
