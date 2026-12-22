//! `cargo riir scan`: inventory a codebase and decide what to port first.

mod classify;
mod count;
mod license;
mod score;
#[cfg(test)]
mod tests;

use crate::cratemap;
use crate::deps::{self, DepHit};
use crate::graph::{self, GraphFile, RawImport, Unresolved};
use crate::lang::{self, Lang};
use crate::verdict::{self, Verdict};
use anyhow::{Context, Result};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

pub use count::count_code;

pub use license::License;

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
    /// `null` when no file or header says.
    pub license: Option<License>,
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
            !(is_dir && classify::is_skipped_dir(e.path(), &e.file_name().to_string_lossy(), &base))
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
    let mut license_headers = BTreeSet::new();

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
        if entry.metadata().map(|m| m.len()).unwrap_or(0) > classify::MAX_FILE_BYTES {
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
                        d.dev |= classify::is_tooling_manifest(&rel);
                        d
                    }),
            );
            modules.add_manifest(&rel, content);
        }
        if let Some(lang) = lang {
            license_headers.extend(license::header(content));
            if !opts.all_dirs && classify::is_generated(&rel, content) {
                generated_files += 1;
                if lang == Lang::Go && !lang::is_test_path(&rel) {
                    // Nothing to port, but the package it belongs to needs what it imports.
                    modules.add_generated(&rel, graph::extract_imports(lang, &rel, content));
                }
                continue;
            }
            // `.fs` is also what people call fragment shaders.
            if lang == Lang::FSharp && classify::is_shader(content) {
                continue;
            }
            if lang == Lang::TypeScript && classify::is_qt_translation(content) {
                continue;
            }
            files.push(FileRec {
                cpp_header: lang == Lang::C
                    && rel.ends_with(".h")
                    && classify::CPP_ONLY.is_match(content),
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
                && !classify::is_aux_path(&f.rel)
                && !classify::is_build_config(&root, &f.rel)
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
            let (score, reasons) = score::score_unit(u, &g.units);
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

    let license = license::detect(&root, license_headers);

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
        license,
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
