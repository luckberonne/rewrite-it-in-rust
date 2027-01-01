//! Read the files of a project, each on its own, so that it can be done in parallel.

use super::count::count_code;
use super::left_out::{self, Skipped};
use super::vendored::{self, LeftOut};
use super::{ScanOptions, classify, gui, rust_side};
use crate::deps::{self, DepHit, OwnPackage};
use crate::graph::{self, RawImport, dir_of};
use crate::lang::{self, Lang};
use crate::shebang;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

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

/// A source file.
pub(super) struct FileRec {
    /// A `.h` file that only a C++ compiler would accept.
    pub cpp_header: bool,
    pub rel: String,
    pub lang: Lang,
    pub bytes: u64,
    pub code: usize,
    pub is_test: bool,
    /// The header of a test framework, as its own text says. Left out if only tests include it.
    pub framework: bool,
    pub imports: Vec<RawImport>,
}

/// What one manifest says.
pub(super) struct Manifest {
    pub rel: String,
    pub hits: Vec<DepHit>,
    pub own: Option<OwnPackage>,
    /// Requirements files it reads its dependencies from.
    pub requirement_files: Vec<(String, bool)>,
    /// The text of a requirements file, which only makes sense next to the others.
    pub requirements: Option<String>,
    /// The text of a manifest that says where the modules of the project are.
    pub modules: Option<String>,
}

/// What one file adds to the report.
#[derive(Default)]
pub(super) struct Seen {
    pub build_system: Option<&'static str>,
    /// A manifest whose dependencies nothing reads.
    pub unread_manifest: Option<String>,
    pub cargo_toml: bool,
    pub ui: bool,
    /// The path and size of a UI file of the web.
    pub web_ui: Option<(String, u64)>,
    /// Other people's code that a tool put into one file.
    pub left_out: Option<LeftOut>,
    /// The licence its first lines name.
    pub license_header: Option<String>,
    /// The path of a file that a generator wrote.
    pub generated: Option<String>,
    /// What a generated Go file imports: the rest of its package needs it too.
    pub generated_imports: Option<(String, Vec<RawImport>)>,
    pub source: Option<FileRec>,
    pub skipped: Option<Skipped>,
    /// The extension of a file that may be code in a language nobody here knows, its path and
    /// its size.
    pub unknown: Option<(String, PathBuf, u64)>,
    pub manifest: Option<Manifest>,
}

/// Everything the files of a project say, in the order they were listed.
#[derive(Default)]
pub(super) struct Project {
    pub seen: Vec<Seen>,
    pub areas: rust_side::Areas,
}

/// Below this, starting threads costs more than it saves.
const PARALLEL_FROM: usize = 64;
/// How many files a thread takes at a time.
const BATCH: usize = 32;

pub(super) fn read_all(root: &Path, paths: &[PathBuf], opts: &ScanOptions) -> Project {
    let read = |path: &PathBuf| {
        let mut rel = path.strip_prefix(root).ok()?;
        // The scan of one file: its name is all the path there is, and a test is what was asked for.
        let alone = rel.as_os_str().is_empty();
        if alone {
            rel = Path::new(path.file_name()?);
        }
        let rel = rel.to_string_lossy().replace('\\', "/");
        let mut seen = read_one(path, rel, opts);
        if alone && let Some(source) = &mut seen.source {
            source.is_test = false;
        }
        Some(seen)
    };
    let threads = std::thread::available_parallelism().map_or(1, |n| n.get().min(8));
    let seen = if paths.len() < PARALLEL_FROM || threads == 1 {
        paths.iter().filter_map(read).collect()
    } else {
        in_parallel(paths, threads, read)
    };
    let mut areas = rust_side::Areas::default();
    for path in paths {
        let (Some(name), Ok(rel)) = (path.file_name(), path.strip_prefix(root)) else {
            continue;
        };
        let name = name.to_string_lossy();
        let is_crate = name == "Cargo.toml";
        if is_crate || deps::is_package_manifest(&name) {
            let rel = rel.to_string_lossy().replace('\\', "/");
            if is_crate {
                areas.add_crate(dir_of(&rel));
            } else {
                areas.add_package(dir_of(&rel));
            }
        }
    }
    Project { seen, areas }
}

/// `read` over every path, with the results in the same order.
fn in_parallel<F>(paths: &[PathBuf], threads: usize, read: F) -> Vec<Seen>
where
    F: Fn(&PathBuf) -> Option<Seen> + Sync,
{
    let next = AtomicUsize::new(0);
    let mut batches: Vec<(usize, Vec<Seen>)> = std::thread::scope(|scope| {
        let work = || {
            let mut done = Vec::new();
            loop {
                let start = next.fetch_add(BATCH, Ordering::Relaxed);
                let Some(rest) = paths.get(start..).filter(|rest| !rest.is_empty()) else {
                    return done;
                };
                let batch = rest.iter().take(BATCH).filter_map(&read).collect();
                done.push((start, batch));
            }
        };
        let workers: Vec<_> = (0..threads).map(|_| scope.spawn(work)).collect();
        workers
            .into_iter()
            .flat_map(|worker| match worker.join() {
                Ok(done) => done,
                Err(panic) => std::panic::resume_unwind(panic),
            })
            .collect()
    });
    batches.sort_unstable_by_key(|(start, _)| *start);
    batches.into_iter().flat_map(|(_, seen)| seen).collect()
}

fn read_one(path: &Path, rel: String, opts: &ScanOptions) -> Seen {
    let name = rel.rsplit('/').next().unwrap_or(&rel);
    let mut seen = Seen {
        // Before the size limit: a build file counts however big it is.
        build_system: deps::build_system(name),
        unread_manifest: (deps::is_unread_manifest(name) && !classify::is_tooling_manifest(&rel))
            .then(|| rel.clone()),
        ..Seen::default()
    };
    seen.cargo_toml = name == "Cargo.toml";
    let extension = path.extension().and_then(|e| e.to_str());
    seen.ui = extension.is_some_and(|e| UI_EXTS.contains(&e));

    let is_manifest = deps::is_manifest(&rel);
    let maybe_tcl = extension == Some("test");
    let lang = Lang::from_path(path).or_else(|| {
        // A script often has no extension, but nothing here needs one to be a manifest.
        (extension.is_none() && !is_manifest).then(|| shebang::sniff(path))?
    });
    let size = path.metadata().map_or(0, |m| m.len());
    if extension.is_some_and(|e| gui::WEB_UI_EXTS.contains(&e)) {
        seen.web_ui = Some((rel.clone(), size));
    }
    let unknown = || left_out::unknown_extension(path).map(|ext| (ext, path.to_path_buf(), size));
    if lang.is_none() && !is_manifest && !maybe_tcl {
        seen.unknown = unknown();
        return seen;
    }
    let bytes = match read_text(path, size) {
        Ok(bytes) => bytes,
        Err(reason) => {
            seen.skipped = Some(Skipped { file: rel, reason });
            return seen;
        }
    };
    let content = String::from_utf8_lossy(&bytes);
    let content = content.strip_prefix('\u{feff}').unwrap_or(&content);

    if is_manifest {
        seen.manifest = Some(read_manifest(&rel, name, content));
    }
    let lang = match lang {
        Some(lang) => classify::actual_language(lang, content),
        None if maybe_tcl && classify::is_tcl(content) => Some(Lang::Tcl),
        None => {
            if !is_manifest {
                seen.unknown = unknown();
            }
            None
        }
    };
    let Some(lang) = lang else { return seen };
    seen.license_header = super::license::header(content);
    if !opts.all_dirs && classify::is_generated(&rel, content) {
        if lang == Lang::Go && !lang::is_test_path(&rel) {
            let imports = graph::extract_imports(lang, &rel, content);
            seen.generated_imports = Some((rel.clone(), imports));
        }
        seen.generated = Some(rel);
        return seen;
    }
    if !opts.all_dirs
        && let Some(reason) = vendored::reason(&rel, lang, content)
            .or_else(|| super::frameworks::single_header(&rel, lang, content))
    {
        seen.web_ui = None;
        seen.left_out = Some(LeftOut {
            code: count_code(lang, content),
            file: rel,
            reason,
        });
        return seen;
    }
    seen.source = Some(FileRec {
        framework: !opts.all_dirs && super::frameworks::is_test_framework(&rel, lang, content),
        cpp_header: lang == Lang::C && rel.ends_with(".h") && classify::CPP_ONLY.is_match(content),
        bytes: size,
        code: count_code(lang, content),
        is_test: maybe_tcl || lang::is_test_path(&rel),
        imports: graph::extract_imports(lang, &rel, content),
        rel,
        lang,
    });
    seen
}

/// The bytes of a text file, or why it cannot be counted.
fn read_text(path: &Path, size: u64) -> Result<Vec<u8>, String> {
    if size > classify::MAX_FILE_BYTES {
        let limit = classify::MAX_FILE_BYTES / 1_000_000;
        return Err(format!("larger than {limit} MB"));
    }
    let bytes = std::fs::read(path).map_err(|e| format!("could not be read: {}", e.kind()))?;
    if bytes.iter().take(8000).any(|&b| b == 0) {
        return Err("not text, or text in UTF-16".to_string());
    }
    Ok(bytes)
}

fn read_manifest(rel: &str, name: &str, content: &str) -> Manifest {
    let tooling = classify::is_tooling_manifest(rel);
    let requirements = deps::is_requirements(rel);
    let mut hits = Vec::new();
    if !requirements {
        hits = deps::parse_manifest(rel, name, content);
        for hit in &mut hits {
            hit.dev |= tooling;
        }
    }
    Manifest {
        hits,
        own: deps::own_package(name, content),
        requirement_files: deps::requirement_files(rel, name, content)
            .into_iter()
            .map(|(file, dev)| (file, dev || tooling))
            .collect(),
        requirements: requirements.then(|| content.to_string()),
        modules: graph::Project::reads(name).then(|| content.to_string()),
        rel: rel.to_string(),
    }
}
