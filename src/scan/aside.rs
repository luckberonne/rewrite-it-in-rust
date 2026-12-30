//! Folders that are in the repository and are not the program: copies of other people's code, the
//! documentation and examples around it, and the playgrounds it is tried in. They are left out of
//! the counts, and said so.

use super::count::count_code;
use super::read::FileRec;
use super::{classify, license};
use crate::lang::{self, Lang};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

/// A folder left out of the counts, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Folder {
    pub dir: String,
    pub files: usize,
    pub code: usize,
    pub reason: &'static str,
}

const COPIES: &str = "copied libraries, with licences of their own";
const AROUND: &str = "documentation, examples or benchmarks";
const PLAYGROUNDS: &str = "playgrounds with private packages, next to published ones";

/// A `deps` folder with copies of libraries, as redis keeps them. The name alone says nothing:
/// one of its folders has to bring a licence text that the project itself does not have.
pub(super) fn is_copied_libraries(dir: &Path, root: &Path) -> bool {
    if dir.file_name().is_none_or(|name| name != "deps") || dir.join("__init__.py").exists() {
        return false;
    }
    let own: BTreeSet<String> = licence_texts(root).collect();
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .any(|library| licence_texts(&library.path()).any(|text| !own.contains(&text)))
}

/// The licence files directly in `dir`, without their line breaks.
fn licence_texts(dir: &Path) -> impl Iterator<Item = String> {
    std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| license::is_license_file(&entry.file_name().to_string_lossy()))
        .filter_map(|entry| license::read(&entry.path()))
        .map(|text| text.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// What is in a folder of copied libraries, and the paths of its sources: the program includes
/// some of them.
pub(super) fn copies(root: &Path, dir: &Path) -> (Folder, Vec<String>) {
    let relative = |path: &Path| {
        let rel = path.strip_prefix(root).unwrap_or(path);
        rel.to_string_lossy().replace('\\', "/")
    };
    let mut folder = Folder {
        dir: relative(dir),
        files: 0,
        code: 0,
        reason: COPIES,
    };
    let mut sources = Vec::new();
    let walk = ignore::WalkBuilder::new(dir)
        .require_git(false)
        .parents(false)
        .build();
    for entry in walk.flatten() {
        if !entry.file_type().is_some_and(|t| t.is_file()) {
            continue;
        }
        let Some(lang) = Lang::from_path(entry.path()) else {
            continue;
        };
        let size = entry.metadata().map_or(0, |m| m.len());
        if size > classify::MAX_FILE_BYTES {
            continue;
        }
        let Ok(bytes) = std::fs::read(entry.path()) else {
            continue;
        };
        folder.files += 1;
        folder.code += count_code(lang, &String::from_utf8_lossy(&bytes));
        sources.push(relative(entry.path()));
    }
    (folder, sources)
}

/// `docs/` or `packages/a/examples/` for a file in it.
fn around(rel: &str, modules: &BTreeSet<String>) -> Option<String> {
    folder_of(rel, modules, classify::is_aux_dir)
}

/// `playground/` for a file in it: a name, which proves nothing without [`unpublished`].
fn playground(rel: &str, modules: &BTreeSet<String>) -> Option<String> {
    folder_of(rel, modules, |name| {
        ["playground", "playgrounds"].contains(&name.to_ascii_lowercase().as_str())
    })
}

/// The outermost folder with such a name that holds a file. Below `src/`, `lib/` or `include/`,
/// it is a module of the program, and so is one in a folder of `modules`.
fn folder_of(rel: &str, modules: &BTreeSet<String>, named: fn(&str) -> bool) -> Option<String> {
    let dirs = lang::layout_depth(rel);
    let mut path = String::new();
    for segment in rel.split('/').take(dirs) {
        if matches!(segment, "src" | "lib" | "include") {
            return None;
        }
        let inside_module = modules.contains(path.trim_end_matches('/'));
        path.push_str(segment);
        if named(segment) {
            return (!inside_module).then_some(path);
        }
        path.push('/');
    }
    None
}

/// Folders with sources of their own that are not the root of a package: in ripgrep,
/// `crates/core/flags/doc/` writes the help of the program, while `crates/grep/examples/` is next
/// to a `Cargo.toml`.
fn code_folders(files: &[FileRec], root: &Path) -> BTreeSet<String> {
    const PACKAGE: &[&str] = &[
        "Cargo.toml",
        "package.json",
        "pyproject.toml",
        "setup.py",
        "go.mod",
        "composer.json",
        "CMakeLists.txt",
        "Makefile",
    ];
    let folders: BTreeSet<&str> = files
        .iter()
        .filter(|f| !f.is_test)
        .filter_map(|f| f.rel.rsplit_once('/').map(|(dir, _)| dir))
        .collect();
    folders
        .into_iter()
        .filter(|dir| !PACKAGE.iter().any(|m| root.join(dir).join(m).exists()))
        .map(str::to_string)
        .collect()
}

/// The playgrounds that are not the program, going by the `package.json` files: the outermost
/// ones in such a folder are all private, and the repository publishes a package outside it.
/// Without both, the playground may be what there is to port.
fn unpublished(manifests: &[&str], root: &Path, modules: &BTreeSet<String>) -> BTreeSet<String> {
    let mut publishes = false;
    // For each playground, its packages: the folder of each, and whether it is private.
    let mut inside: BTreeMap<String, Vec<(&str, bool)>> = BTreeMap::new();
    for rel in manifests {
        let Some(dir) = rel.strip_suffix("package.json") else {
            continue;
        };
        let json = std::fs::read_to_string(root.join(rel))
            .ok()
            .and_then(|text| {
                serde_json::from_str::<serde_json::Value>(text.trim_start_matches('\u{feff}')).ok()
            });
        let private = json.as_ref().is_some_and(|j| j["private"] == true);
        match playground(rel, modules) {
            Some(folder) => inside.entry(folder).or_default().push((dir, private)),
            None => {
                publishes |= !private
                    && json.is_some_and(|j| j["name"].is_string())
                    && !classify::is_tooling_manifest(rel);
            }
        }
    }
    if !publishes {
        return BTreeSet::new();
    }
    inside
        .into_iter()
        // A package inside another one is often a made-up dependency of it, without the flag.
        .filter(|(_, packages)| {
            packages
                .iter()
                .filter(|(dir, _)| {
                    !packages
                        .iter()
                        .any(|(outer, _)| outer != dir && dir.starts_with(outer))
                })
                .all(|&(_, private)| private)
        })
        .map(|(folder, _)| folder)
        .collect()
}

/// Takes documentation, examples and playgrounds out of the program's files. A repository with no
/// code anywhere else is about them: then they all count. Their tests stay, as tests. Also gives
/// the playgrounds left out: what their packages depend on is not needed to run the program.
pub(super) fn leave_out(
    files: &mut Vec<FileRec>,
    root: &Path,
    manifests: &[&str],
) -> (Vec<Folder>, Vec<String>) {
    let modules = code_folders(files, root);
    let playgrounds = unpublished(manifests, root, &modules);
    let aside = |rel: &str| {
        playground(rel, &modules)
            .filter(|dir| playgrounds.contains(dir))
            .map(|dir| (dir, PLAYGROUNDS))
            .or_else(|| around(rel, &modules).map(|dir| (dir, AROUND)))
    };
    let program = |f: &FileRec| !f.is_test && aside(&f.rel).is_none();
    if !files.iter().any(|f| program(f) && f.code > 0) {
        return (Vec::new(), Vec::new());
    }
    let mut folders: BTreeMap<String, Folder> = BTreeMap::new();
    files.retain(|f| {
        let Some((dir, reason)) = aside(&f.rel).filter(|_| !f.is_test) else {
            return true;
        };
        let folder = folders.entry(dir.clone()).or_insert(Folder {
            dir,
            files: 0,
            code: 0,
            reason,
        });
        folder.files += 1;
        folder.code += f.code;
        false
    });
    (
        folders.into_values().collect(),
        playgrounds.into_iter().collect(),
    )
}

/// One sentence per reason: `12,000 lines in deps/ not counted: …`.
pub fn describe(folders: &[Folder]) -> Vec<String> {
    const SHOWN: usize = 3;
    [COPIES, AROUND, PLAYGROUNDS]
        .iter()
        .filter_map(|&reason| {
            let mut of_it: Vec<&Folder> = folders
                .iter()
                .filter(|f| f.reason == reason && f.code > 0)
                .collect();
            of_it.sort_by(|a, b| b.code.cmp(&a.code).then(a.dir.cmp(&b.dir)));
            let code: usize = of_it.iter().map(|f| f.code).sum();
            let shown: Vec<String> = of_it
                .iter()
                .take(SHOWN)
                .map(|f| format!("{}/", f.dir))
                .collect();
            let more = match of_it.len().saturating_sub(SHOWN) {
                0 => String::new(),
                n => format!(" and {n} more"),
            };
            let lines = if code == 1 { "line" } else { "lines" };
            (!of_it.is_empty()).then(|| {
                format!(
                    "{} {lines} in {}{more} not counted: {reason} (--all-dirs counts them).",
                    crate::ui::thousands(code),
                    shown.join(", ")
                )
            })
        })
        .collect()
}
