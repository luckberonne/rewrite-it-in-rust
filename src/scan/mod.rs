//! `cargo riir scan`: inventory a codebase and decide what to port first.

mod aside;
mod classify;
mod contract_files;
mod count;
mod driver_imports;
mod frameworks;
mod gui;
mod left_out;
mod license;
pub(crate) mod named_imports;
mod read;
mod rust_side;
mod score;
#[cfg(test)]
mod tests;
mod vendored;

use crate::cratemap;
use crate::deps::{self, DepHit, OwnPackage, Requirements};
use crate::graph::{self, GraphFile, RawImport, Unresolved};
use crate::lang::Lang;
use crate::verdict::{self, Verdict};
use anyhow::{Context, Result};
use ignore::DirEntry;
use left_out::Unknown;
use read::{FileRec, Manifest, Project};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

pub use aside::{Folder, describe as describe_folders};
pub(crate) use contract_files::{
    helpers, is_called_a_driver, is_rust_driver, judge_programs, named_files, omissions,
    runs_rust_driver,
};
pub use count::count_code;
pub use left_out::{Skipped, Uncounted, describe as describe_uncounted};
pub use license::License;
pub use rust_side::RustSide;
pub use vendored::LeftOut;

#[derive(Debug, Clone, Default)]
pub struct ScanOptions {
    /// Also count vendored and generated code (node_modules, vendor, build…), documentation,
    /// examples and playgrounds, the helpers of the crates of a port in progress, and what
    /// `riir.toml` names to judge it.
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
    /// Those files: whoever orders them by hand has to know which they are.
    pub paths: Vec<String>,
}

/// A source file so big that it can outweigh the rest of the project.
#[derive(Debug, Clone, Serialize)]
pub struct LargeFile {
    pub file: String,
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
    /// Manifests whose dependencies were not read: their format is not known here.
    pub manifests_not_read: Vec<String>,
    pub units: Vec<Unit>,
    pub cycles: Vec<Vec<String>>,
    /// What to do about each of `cycles`, in the same order: port it whole, or the cheapest cuts.
    pub cycle_advice: Vec<graph::CycleAdvice>,
    /// Where the time goes, when `--profile` was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<crate::profile::ProfileReport>,
    /// What changes most and together in git, when `--history` was given.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub history: Option<crate::history::HistoryReport>,
    pub unresolved: UnresolvedCount,
    pub not_analyzed: Vec<NotAnalyzed>,
    /// Generated source files left out of every count.
    pub generated_files: usize,
    /// The grammars next to them (`parser.y`): what there is to port instead.
    pub generated_from: Vec<String>,
    /// Amalgamations and bundles: other people's code in one file, left out of every count.
    pub left_out: Vec<LeftOut>,
    /// Copied libraries in `deps/`, documentation, examples and playgrounds: left out of every
    /// count.
    pub folders_left_out: Vec<Folder>,
    /// Text files in languages this tool does not know, by extension, when there are enough of
    /// them to matter.
    pub not_counted: Vec<Uncounted>,
    /// Files that should be source code and could not be read as such.
    pub skipped: Vec<Skipped>,
    /// Counted like any other file, and worth a look: often a whole library in one file.
    pub large_files: Vec<LargeFile>,
    /// Scripts, build files and tests that only serve the crates of a port in progress, left
    /// out of every count.
    pub rust_side: RustSide,
    pub signals: Signals,
    /// `null` when no file or header says.
    pub license: Option<License>,
    pub verdict: Verdict,
}

impl ScanReport {
    /// Said next to the dependencies: a count of none would read as if there were none.
    pub fn unread_manifests(&self) -> Option<String> {
        let shown: Vec<&str> = self
            .manifests_not_read
            .iter()
            .take(3)
            .map(String::as_str)
            .collect();
        let more = match self.manifests_not_read.len() - shown.len() {
            0 => String::new(),
            n => format!(" and {n} more"),
        };
        (!shown.is_empty()).then(|| {
            format!(
                "The dependencies in {}{more} were not read: their format is not known here.",
                shown.join(", ")
            )
        })
    }

    /// Units to port first, in plan order: never part of a cycle, and never waiting on one,
    /// even through other units. Ranking a later wave ahead of an unbroken cycle it depends on
    /// would suggest porting code whose dependencies can't be ported yet. Units whose imports were
    /// not all followed go last: they may be waiting on something nobody sees. Scripts, tools and
    /// example apps that the program does not use come after the program itself.
    pub fn first_targets(&self, n: usize) -> Vec<&Unit> {
        // Units come in wave order, and a unit outside a cycle only depends on lower waves,
        // so one pass sees every dependency before the units that need it.
        let mut blocked: HashSet<&str> = HashSet::new();
        let mut out = Vec::new();
        for u in &self.units {
            if u.tangled || u.depends_on.iter().any(|d| blocked.contains(d.as_str())) {
                blocked.insert(&u.id);
            } else if u.code > 0 {
                out.push(u);
            }
        }
        // A unit that is only headers has little to port on its own: the modules come first.
        let helper = |u: &Unit| u.files.iter().all(|f| classify::is_helper_file(f));
        // What the program imports is part of it, wherever it is kept.
        let imported: HashSet<&str> = self
            .units
            .iter()
            .filter(|u| !helper(u))
            .flat_map(|u| u.depends_on.iter().map(String::as_str))
            .collect();
        out.sort_by_key(|u| {
            let aside = helper(u) && !imported.contains(u.id.as_str());
            (aside, !u.certain, score::header_only(&u.files))
        });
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
    let copied: Arc<Mutex<Vec<PathBuf>>> = Arc::default();
    if !opts.all_dirs {
        let base = root.clone();
        let copied = Arc::clone(&copied);
        builder.filter_entry(move |e| {
            if !e.file_type().is_some_and(|t| t.is_dir()) {
                return true;
            }
            if classify::is_skipped_dir(e.path(), &e.file_name().to_string_lossy(), &base) {
                return false;
            }
            let copies = aside::is_copied_libraries(e.path(), &base);
            if copies && let Ok(mut all) = copied.lock() {
                all.push(e.path().to_path_buf());
            }
            !copies
        });
    }

    let paths: Vec<PathBuf> = builder
        .build()
        .flatten()
        .filter(|entry| entry.file_type().is_some_and(|t| t.is_file()))
        .map(DirEntry::into_path)
        .collect();
    let Project { seen, areas } = read::read_all(&root, &paths, opts);

    let mut files: Vec<FileRec> = Vec::new();
    let mut manifests: Vec<Manifest> = Vec::new();
    let mut build_systems: BTreeSet<&str> = BTreeSet::new();
    let mut manifests_not_read: Vec<String> = Vec::new();
    let mut generated: Vec<String> = Vec::new();
    let mut skipped: Vec<Skipped> = Vec::new();
    let mut unknown = Unknown::default();
    let mut generated_imports = Vec::new();
    let mut ui_files = 0usize;
    let mut has_cargo_toml = false;
    let mut license_headers = BTreeSet::new();
    let mut left_out = Vec::new();
    let mut web_ui = Vec::new();
    for one in seen {
        build_systems.extend(one.build_system);
        manifests_not_read.extend(one.unread_manifest);
        generated.extend(one.generated);
        generated_imports.extend(one.generated_imports);
        skipped.extend(one.skipped);
        if let Some((extension, path, bytes)) = one.unknown {
            unknown.add(extension, path, bytes);
        }
        ui_files += usize::from(one.ui && one.left_out.is_none());
        web_ui.extend(one.web_ui);
        left_out.extend(one.left_out);
        has_cargo_toml |= one.cargo_toml;
        license_headers.extend(one.license_header);
        files.extend(one.source);
        manifests.extend(one.manifest);
    }
    manifests_not_read.sort();
    files.sort_by(|a, b| a.rel.cmp(&b.rel));
    frameworks::leave_out(&mut files, &mut left_out);
    if !opts.all_dirs {
        contract_files::leave_out(&root, &mut files, &mut left_out);
    }
    // The walk lists files in an order of its own on each system.
    left_out.sort_by(|a: &LeftOut, b| a.file.cmp(&b.file));
    let not_counted = unknown.report(files.iter().map(|f| f.bytes).sum());
    let generated_from = grammars_of(&generated, &root, &paths);

    // What only serves the crates of a port that has started. Seen on its own, nothing sets it
    // apart, so `--all-dirs` counts it like everything else.
    let port = areas.into_port(files.iter().map(|f| (f.rel.as_str(), f.lang)));
    let on_rust_side = |rel: &str| !opts.all_dirs && port.owns(rel);
    let (support, mut files): (Vec<FileRec>, Vec<FileRec>) = files
        .into_iter()
        .partition(|f| f.lang != Lang::Rust && on_rust_side(&f.rel));
    let rust_side = port.summary(support.iter().map(|f| f.rel.as_str()));

    let mut folders_left_out = Vec::new();
    let mut playgrounds = Vec::new();
    if !opts.all_dirs {
        let paths: Vec<&str> = manifests.iter().map(|m| m.rel.as_str()).collect();
        (folders_left_out, playgrounds) = aside::leave_out(&mut files, &root, &paths);
    }
    let in_playground = |rel: &str| {
        playgrounds.iter().any(|dir: &String| {
            rel.strip_prefix(dir.as_str())
                .is_some_and(|rest| rest.starts_with('/'))
        })
    };
    // Their pages are no part of the program's interface either.
    let pages = web_ui.len();
    web_ui.retain(|(rel, _)| !in_playground(rel));
    ui_files -= pages - web_ui.len();

    // Names this repository publishes: depending on them is not third-party.
    let mut own_packages: Vec<OwnPackage> = Vec::new();
    let mut modules = graph::Project::new(&root);
    for dir in copied.lock().map(|all| all.clone()).unwrap_or_default() {
        let (folder, sources) = aside::copies(&root, &dir);
        folders_left_out.push(folder);
        modules.add_copied(sources);
    }
    folders_left_out.sort_by(|a, b| a.dir.cmp(&b.dir));
    let mut hits: Vec<DepHit> = Vec::new();
    let mut requirements = Requirements::default();
    for m in manifests {
        hits.extend(m.hits);
        if let Some(content) = m.requirements {
            requirements.add(&m.rel, &content, classify::is_tooling_manifest(&m.rel));
        }
        for (rel, dev) in m.requirement_files {
            requirements.declare(rel, dev);
        }
        if let Some(content) = m.modules {
            modules.add_manifest(&m.rel, &content);
        }
        own_packages.extend(m.own);
    }
    hits.extend(requirements.resolve(&root));
    for hit in &mut hits {
        hit.dev |= on_rust_side(&hit.source) || in_playground(&hit.source);
    }

    // The website of a program is not the program. A repository whose own manifest declares
    // nothing may well be the website itself.
    let root_declares = hits
        .iter()
        .any(|h| h.declared && !h.dev && !h.source.contains('/'));
    for hit in &mut hits {
        hit.dev |= root_declares && classify::is_site_manifest(&hit.source);
    }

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

    // A `tool` module that the code also imports is a dependency like any other.
    for hit in hits.iter_mut().filter(|h| h.ecosystem == "go" && h.dev) {
        hit.dev = classify::is_tooling_manifest(&hit.source)
            || on_rust_side(&hit.source)
            || !files.iter().filter(|f| !f.is_test).any(|f| {
                f.imports
                    .iter()
                    .any(|i| matches!(i, RawImport::Go(path) if in_module(path, &hit.name)))
            });
    }
    for (rel, imports) in generated_imports {
        // Nothing to port, but the package it belongs to needs what it imports.
        modules.add_generated(&rel, imports);
    }
    hits.extend(imported(&files, &modules));
    // A Gemfile in a project that is not Ruby only holds its release tools.
    let ruby: usize = files
        .iter()
        .filter(|f| f.lang == Lang::Ruby && !f.is_test)
        .map(|f| f.code)
        .sum();
    let all: usize = files.iter().filter(|f| !f.is_test).map(|f| f.code).sum();
    if own_packages.iter().all(|own| own.ecosystem != "ruby") && ruby * 10 < all {
        for h in hits.iter_mut().filter(|h| h.source.ends_with("Gemfile")) {
            h.dev = true;
        }
    }
    // Packages of one repository depend on each other: those are not third-party.
    hits.retain(|h| !own_packages.iter().any(|own| own.is(h)));
    let is_gui = |name: &str| GUI_NAMES.contains(&cratemap::normalize(name).as_str());
    let gui_hits: Vec<&DepHit> = hits.iter().filter(|h| !h.dev && is_gui(&h.name)).collect();
    // Web UI files that are not counted as code are part of the source all the same.
    let counted: HashSet<&str> = files.iter().map(|f| f.rel.as_str()).collect();
    let parts: Vec<gui::Part> = files
        .iter()
        .filter(|f| !f.is_test)
        .map(|f| (f.rel.as_str(), f.bytes))
        .chain(
            web_ui
                .iter()
                .filter(|(rel, _)| !counted.contains(rel.as_str()))
                .map(|(rel, bytes)| (rel.as_str(), *bytes)),
        )
        .map(|(rel, bytes)| gui::Part {
            rel,
            bytes,
            web_ui: gui::WEB_UI_EXTS
                .iter()
                .any(|e| rel.rsplit_once('.').is_some_and(|(_, found)| found == *e)),
        })
        .collect();
    let gui_is_minor = gui::is_minor(&gui_hits, &parts);
    // Desktop UI files have no size to weigh them by: five of them count, as they always did.
    let desktop_ui_files = ui_files.saturating_sub(web_ui.len());
    let scored_ui_files = if gui_is_minor && desktop_ui_files == 0 {
        0
    } else {
        ui_files
    };
    let dependencies = dedupe_deps(hits);

    let mut gui_dependencies: Vec<String> = dependencies
        .iter()
        .filter(|d| !d.dev && is_gui(&d.name))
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
    let ids: Vec<String> = g.units.iter().map(|u| u.id.clone()).collect();
    let scores: Vec<_> = g
        .units
        .iter()
        .map(|u| score::score_unit(u, &g.units))
        .collect();
    let mut units: Vec<Unit> = g
        .units
        .into_iter()
        .zip(scores)
        .map(|(u, (score, reasons))| Unit {
            id: u.id,
            language: u.lang.name().to_string(),
            files: u.files,
            code: u.code,
            depends_on: u.deps.iter().map(|&d| ids[d].clone()).collect(),
            used_by: u.used_by,
            wave: u.wave,
            tangled: u.tangled,
            score,
            reasons,
            types_from: u.types.iter().map(|&t| ids[t].clone()).collect(),
            vendored: u.vendored,
            unresolved: u.unresolved,
            certain: u.certain,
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
        .map(|c| c.iter().map(|&i| ids[i].clone()).collect())
        .collect();

    let mut not_analyzed_map: BTreeMap<Lang, (usize, Vec<String>)> = BTreeMap::new();
    for f in files
        .iter()
        .filter(|f| !f.is_test && !f.lang.graph_supported() && f.lang != Lang::Rust)
    {
        let e = not_analyzed_map.entry(f.lang).or_default();
        e.0 += f.code;
        e.1.push(f.rel.clone());
    }
    let not_analyzed = not_analyzed_map
        .into_iter()
        .map(|(l, (code, paths))| NotAnalyzed {
            language: l.name().to_string(),
            files: paths.len(),
            code,
            paths,
        })
        .collect();

    let declared: Vec<&Dependency> = dependencies
        .iter()
        .filter(|d| d.declared && !d.dev)
        .collect();
    let lang_code: Vec<(Lang, usize)> = languages.iter().map(|l| (l.lang, l.code)).collect();
    let large_files = files
        .iter()
        .filter(|f| f.bytes >= classify::LARGE_FILE_BYTES)
        .map(|f| LargeFile {
            file: f.rel.to_string(),
            code: f.code,
        })
        .collect();
    let mut verdict = verdict::evaluate(&verdict::Inputs {
        languages: &lang_code,
        total_code,
        test_code,
        declared_deps: declared.len(),
        mapped_deps: declared.iter().filter(|d| d.mapped).count(),
        gui: if gui_is_minor { &[] } else { &gui_dependencies },
        ui_files: scored_ui_files,
        units: units.len(),
        tangled_units: units.iter().filter(|u| u.tangled).count(),
    });

    let penalised = !gui_dependencies.is_empty() || ui_files >= 5;
    if gui_is_minor && penalised && scored_ui_files < 5 {
        let what = match gui_dependencies.as_slice() {
            [] => format!("{ui_files} UI files"),
            names => names.join(", "),
        };
        verdict.cons.push(format!(
            "GUI code ({what}) is a small part of the source: not counted against the score"
        ));
    }

    let anything_left = !(generated.is_empty()
        && left_out.is_empty()
        && folders_left_out.is_empty()
        && skipped.is_empty()
        && not_counted.is_empty());
    if files.is_empty() && anything_left {
        verdict.summary = if not_counted.is_empty() {
            "Nothing to count here: see what was left out.".to_string()
        } else {
            "The code here is in a language that this does not read: see what was not counted."
                .to_string()
        };
    }

    let license = license::detect(&root, license_headers);

    Ok(ScanReport {
        tool: format!("cargo-riir {}", env!("CARGO_PKG_VERSION")),
        root: root.display().to_string(),
        project,
        files: files.len(),
        total_code,
        test_code,
        languages,
        build_systems: build_systems.into_iter().map(String::from).collect(),
        dependencies,
        units,
        cycles,
        cycle_advice: g.advice,
        profile: None,
        history: None,
        unresolved,
        not_analyzed,
        generated_files: generated.len(),
        manifests_not_read,
        generated_from,
        left_out,
        folders_left_out,
        not_counted,
        skipped,
        large_files,
        license,
        rust_side,
        signals: Signals {
            gui_dependencies,
            ui_files,
            has_cargo_toml,
            go_modules: modules.go_modules().map(String::from).collect(),
        },
        verdict,
    })
}

/// `src/parser.y` for a generated `src/parser.c` or `src/parser.tab.h`.
fn grammars_of(generated: &[String], root: &Path, paths: &[PathBuf]) -> Vec<String> {
    let base = |rel: &str| {
        let file = rel.rsplit('/').next().unwrap_or(rel);
        let stem = file.split('.').next().unwrap_or(file);
        rel[..rel.len() - file.len() + stem.len()].to_string()
    };
    let written: HashSet<String> = generated.iter().map(|rel| base(rel)).collect();
    let mut out: Vec<String> = paths
        .iter()
        .filter(|p| {
            !written.is_empty()
                && p.extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(classify::is_grammar)
        })
        .filter_map(|p| p.strip_prefix(root).ok())
        .map(|rel| rel.to_string_lossy().replace('\\', "/"))
        .filter(|rel| written.contains(&base(rel)))
        .collect();
    out.sort();
    out
}

/// Dependencies guessed from imports and includes, kept only when the crate map knows them.
fn imported(files: &[FileRec], modules: &graph::Project) -> Vec<DepHit> {
    let map = cratemap::map();
    let mut hits = Vec::new();
    // Every folder and module of the project shadows a third-party module of that name. A
    // script without extension cannot be imported.
    let internal_py: HashSet<&str> = files
        .iter()
        .filter(|f| f.lang == Lang::Python)
        .flat_map(|f| {
            let module = graph::strip_ext(&f.rel);
            let importable = module.len() < f.rel.len();
            let path = if importable {
                module
            } else {
                graph::dir_of(&f.rel)
            };
            path.split('/')
        })
        .collect();
    for imp in files.iter().flat_map(|f| &f.imports) {
        match imp {
            RawImport::SysInclude(inc) => {
                let known = |key: &String| map.lookup("c", key).is_some();
                if let Some(key) = deps::include_keys(inc).into_iter().find(known) {
                    hits.push(DepHit::from_import("c", key, format!("#include <{inc}>")));
                }
            }
            // A vendored stb library is left out of the units, but the program still depends on
            // it: it is a library to replace, like the one it would be if it were a system header.
            RawImport::Include(inc) => {
                if let Some(key) = frameworks::stb_key(inc).filter(|k| map.lookup("c", k).is_some())
                {
                    hits.push(DepHit::from_import(
                        "c",
                        key,
                        format!("#include \"{inc}\" (vendored)"),
                    ));
                }
            }
            RawImport::Py {
                module, level: 0, ..
            } => {
                let top = module.split('.').next().unwrap_or(module);
                if !internal_py.contains(top) && map.lookup("python", top).is_some() {
                    let source = "import".to_string();
                    hits.push(DepHit::from_import("python", top.to_string(), source));
                }
            }
            RawImport::Go(path) => {
                let internal = modules.go_modules().any(|module| in_module(path, module));
                if !internal && map.lookup("go", path).is_some() {
                    let source = "import".to_string();
                    hits.push(DepHit::from_import("go", path.clone(), source));
                }
            }
            _ => {}
        }
    }
    hits
}

/// Is this Go import path the module, or a package inside it?
fn in_module(path: &str, module: &str) -> bool {
    path.strip_prefix(module)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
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
