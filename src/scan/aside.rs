//! Folders that are in the repository and are not the program: copies of other people's code, and
//! the documentation and examples around it. They are left out of the counts, and said so.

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

/// `docs/` or `packages/a/examples/` for a file in it. Below `src/`, `lib/` or `include/`, a
/// folder with such a name is a module of the program, and so is one in a folder of `modules`.
fn around(rel: &str, modules: &BTreeSet<String>) -> Option<String> {
    let dirs = lang::layout_depth(rel);
    let mut path = String::new();
    for segment in rel.split('/').take(dirs) {
        if matches!(segment, "src" | "lib" | "include") {
            return None;
        }
        let inside_module = modules.contains(path.trim_end_matches('/'));
        path.push_str(segment);
        if classify::is_aux_dir(segment) {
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

/// Takes documentation and examples out of the program's files. A repository with no code
/// anywhere else is about them: then they all count. Their tests stay, as tests.
pub(super) fn leave_out(files: &mut Vec<FileRec>, root: &Path) -> Vec<Folder> {
    let modules = code_folders(files, root);
    let program = |f: &FileRec| !f.is_test && around(&f.rel, &modules).is_none();
    if !files.iter().any(|f| program(f) && f.code > 0) {
        return Vec::new();
    }
    let mut folders: BTreeMap<String, Folder> = BTreeMap::new();
    files.retain(|f| {
        let Some(dir) = around(&f.rel, &modules).filter(|_| !f.is_test) else {
            return true;
        };
        let folder = folders.entry(dir.clone()).or_insert(Folder {
            dir,
            files: 0,
            code: 0,
            reason: AROUND,
        });
        folder.files += 1;
        folder.code += f.code;
        false
    });
    folders.into_values().collect()
}

/// One sentence per reason: `12,000 lines in deps/ not counted: …`.
pub fn describe(folders: &[Folder]) -> Vec<String> {
    const SHOWN: usize = 3;
    [COPIES, AROUND]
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
