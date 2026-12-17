//! `cargo riir scan`: inventory a codebase and decide what to port first.

use crate::cratemap;
use crate::deps::{self, DepHit};
use crate::graph::{self, GraphFile, RawImport};
use crate::lang::{self, Family, Lang};
use crate::verdict::{self, Verdict};
use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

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
    // A Python package, or anything below `src/`, is source code whatever it is called.
    let is_source = AMBIGUOUS_SKIP_DIRS.contains(&name)
        && (path.join("__init__.py").exists()
            || path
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

fn is_aux_path(rel: &str) -> bool {
    let mut segments: Vec<&str> = rel.split('/').collect();
    segments.pop();
    segments
        .iter()
        .take(lang::layout_depth(rel))
        .any(|s| AUX_DIRS.contains(s))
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
    pub not_analyzed: Vec<NotAnalyzed>,
    pub signals: Signals,
    pub verdict: Verdict,
}

impl ScanReport {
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
    rel: String,
    lang: Lang,
    code: usize,
    is_test: bool,
    imports: Vec<RawImport>,
}

/// Count lines that are neither blank nor whole-line comments.
pub fn count_code(lang: Lang, content: &str) -> usize {
    let prefixes = lang.comment_prefixes();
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
    let mut own_gems: Vec<String> = Vec::new();
    let mut build_systems: BTreeSet<String> = BTreeSet::new();
    let mut go_modules: Vec<(String, String)> = Vec::new();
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
        if entry.metadata().map(|m| m.len()).unwrap_or(0) > MAX_FILE_BYTES {
            continue;
        }

        if let Some(bs) = deps::build_system(&name) {
            build_systems.insert(bs.to_string());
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
            if let Some(gem) = name.strip_suffix(".gemspec") {
                own_gems.push(gem.to_string());
            }
            hits.extend(
                deps::parse_manifest(&rel, &name, content)
                    .into_iter()
                    .map(|mut d| {
                        d.dev |= is_tooling_manifest(&rel);
                        d
                    }),
            );
            if name == "go.mod"
                && let Some(module) = content
                    .lines()
                    .find_map(|l| l.trim().strip_prefix("module "))
            {
                go_modules.push((
                    module.trim().trim_matches('"').to_string(),
                    graph::dir_of(&rel).to_string(),
                ));
            }
        }
        if let Some(lang) = lang {
            files.push(FileRec {
                code: count_code(lang, content),
                is_test: lang::is_test_path(&rel),
                imports: graph::extract_imports(lang, content),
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
    if !has_c_sources && has_cpp {
        for f in files.iter_mut().filter(|f| f.lang == Lang::C) {
            f.lang = Lang::Cpp;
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
                    let internal = go_modules
                        .iter()
                        .any(|(m, _)| path == m || path.starts_with(&format!("{m}/")));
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
    // Gems of one repository depend on each other: those are not third-party.
    hits.retain(|h| h.ecosystem != "ruby" || !own_gems.contains(&h.name));
    let dependencies = dedupe_deps(hits);

    let mut gui_dependencies: Vec<String> = dependencies
        .iter()
        .filter(|d| !d.dev && GUI_NAMES.contains(&cratemap::normalize(&d.name).as_str()))
        .map(|d| d.name.clone())
        .collect();
    gui_dependencies.dedup();

    // Import graph over non-test sources of supported languages.
    let graph_files: Vec<GraphFile> = files
        .iter()
        .filter(|f| !f.is_test && !is_aux_path(&f.rel) && f.lang.graph_supported())
        .map(|f| GraphFile {
            rel: &f.rel,
            lang: f.lang,
            code: f.code,
            imports: &f.imports,
        })
        .collect();
    let g = graph::build(&graph_files, &go_modules);
    let mut units: Vec<Unit> = g
        .units
        .iter()
        .map(|u| {
            let (score, reasons) = score_unit(u);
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
            }
        })
        .collect();
    units.sort_by(|a, b| {
        a.wave
            .cmp(&b.wave)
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
        not_analyzed,
        signals: Signals {
            gui_dependencies,
            ui_files,
            has_cargo_toml,
            go_modules: go_modules.into_iter().map(|(m, _)| m).collect(),
        },
        verdict,
    })
}

fn dedupe_deps(mut hits: Vec<DepHit>) -> Vec<Dependency> {
    // Declared (manifest) hits win over guesses.
    hits.sort_by_key(|h| (!h.declared, h.dev));
    let map = cratemap::map();
    let mut seen: HashSet<(String, String)> = HashSet::new();
    let mut out = Vec::new();
    for h in hits {
        let idx = map.lookup_index(h.ecosystem, &h.name);
        if idx.is_none() && !h.declared {
            continue;
        }
        let key = match idx {
            Some(i) => (h.ecosystem.to_string(), format!("#{i}")),
            None => (h.ecosystem.to_string(), cratemap::normalize(&h.name)),
        };
        if !seen.insert(key) {
            continue;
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

fn score_unit(u: &graph::UnitNode) -> (i32, Vec<String>) {
    let mut score = 100 - 10 * u.wave as i32;
    let mut reasons = Vec::new();
    if u.tangled {
        score -= 40;
        reasons.push("in a dependency cycle: cut the cycle before porting".to_string());
    } else if u.wave == 0 {
        reasons.push("leaf: depends on nothing internal".to_string());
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
}
