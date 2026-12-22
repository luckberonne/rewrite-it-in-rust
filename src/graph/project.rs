//! What the project says about its own modules, collected while the scan walks it.

use super::RawImport;
use super::js::Package;
use super::paths::dir_of;
use crate::cratemap;
use std::collections::HashSet;
use std::path::{Path, PathBuf};

/// Configuration files larger than this are not written by a person.
const MAX_CONFIG_BYTES: u64 = 1_500_000;

#[derive(Default)]
pub struct Project {
    /// `None` when there is no disk behind the files, as in unit tests.
    root: Option<PathBuf>,
    /// (module path, directory) from the go.mod files.
    pub(super) go_modules: Vec<(String, String)>,
    pub(super) packages: Vec<Package>,
    /// Python packages that a manifest declares.
    pub(super) libraries: HashSet<String>,
    /// Imports of the Go files that are left out because a tool writes them.
    pub(super) generated: Vec<(String, Vec<RawImport>)>,
}

impl Project {
    pub fn new(root: &Path) -> Self {
        Self {
            root: Some(root.to_path_buf()),
            ..Self::default()
        }
    }

    /// The manifests that `add_manifest` has a use for, by file name.
    pub fn reads(name: &str) -> bool {
        matches!(name, "go.mod" | "package.json")
    }

    /// Takes what the import graph needs from a manifest.
    pub fn add_manifest(&mut self, rel: &str, content: &str) {
        let dir = dir_of(rel);
        match super::paths::file_name(rel) {
            "go.mod" => {
                let module = super::go::module_path(content);
                self.go_modules.extend(module.map(|m| (m, dir.to_string())));
            }
            "package.json" => self.packages.extend(Package::parse(dir, content)),
            _ => {}
        }
    }

    /// A dependency that a manifest declares: a file with its name is not it.
    pub fn add_library(&mut self, ecosystem: &str, name: &str) {
        if ecosystem == "python" {
            self.libraries.insert(cratemap::normalize(name));
        }
    }

    pub fn add_generated(&mut self, rel: &str, imports: Vec<RawImport>) {
        self.generated.push((rel.to_string(), imports));
    }

    /// Paths of the Go modules of this repository.
    pub fn go_modules(&self) -> impl Iterator<Item = &str> {
        self.go_modules.iter().map(|(module, _)| module.as_str())
    }

    /// Is there a file, whether or not the scan reads it?
    pub(super) fn exists(&self, rel: &str) -> bool {
        self.root.as_ref().is_some_and(|r| r.join(rel).is_file())
    }

    pub(super) fn has_folder(&self, rel: &str) -> bool {
        self.root.as_ref().is_some_and(|r| r.join(rel).is_dir())
    }

    pub(super) fn read(&self, rel: &str) -> Option<String> {
        let path = self.root.as_ref()?.join(rel);
        let meta = std::fs::metadata(&path).ok()?;
        if !meta.is_file() || meta.len() > MAX_CONFIG_BYTES {
            return None;
        }
        std::fs::read_to_string(path).ok()
    }
}
