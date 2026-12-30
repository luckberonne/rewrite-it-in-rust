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
    /// The sources of the copied libraries that are left out.
    copied: Vec<String>,
}

/// Is `rel`, which exists, written like this on disk? macOS and Windows also find `a.py` as `A.py`,
/// and then the class `A` would be a module, and the plan another one than on Linux.
fn is_spelled(root: &Path, rel: &str) -> bool {
    let mut dir = root.to_path_buf();
    rel.split('/').all(|part| {
        let there = matches!(part, "" | "." | "..")
            || std::fs::read_dir(&dir)
                // A folder that can be entered and not listed: nothing says it is wrong.
                .map_or(true, |mut names| {
                    names.any(|n| n.is_ok_and(|n| n.file_name() == part))
                });
        dir.push(part);
        there
    })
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

    pub fn add_copied(&mut self, sources: Vec<String>) {
        self.copied.extend(sources);
    }

    pub(super) fn is_copied(&self, rel: &str) -> bool {
        self.copied.iter().any(|c| c == rel)
    }

    /// Is there a copied source whose path ends with `spec`?
    pub(super) fn has_copied(&self, spec: &str) -> bool {
        let spec = spec.trim_start_matches("./").trim_start_matches("../");
        self.copied.iter().any(|c| {
            c.strip_suffix(spec)
                .is_some_and(|dir| dir.is_empty() || dir.ends_with('/'))
        })
    }

    /// Paths of the Go modules of this repository.
    pub fn go_modules(&self) -> impl Iterator<Item = &str> {
        self.go_modules.iter().map(|(module, _)| module.as_str())
    }

    /// Is there a file, whether or not the scan reads it?
    pub(super) fn exists(&self, rel: &str) -> bool {
        self.root
            .as_ref()
            .is_some_and(|r| r.join(rel).is_file() && is_spelled(r, rel))
    }

    pub(super) fn has_folder(&self, rel: &str) -> bool {
        self.root
            .as_ref()
            .is_some_and(|r| r.join(rel).is_dir() && is_spelled(r, rel))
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_the_one_on_disk() {
        let root = std::env::temp_dir().join(format!("riir-spelled-{}", std::process::id()));
        std::fs::create_dir_all(root.join("pkg")).unwrap();
        std::fs::write(root.join("pkg/a.py"), "").unwrap();
        // Asked directly, because on Linux the other spellings are not found at all.
        for (rel, same) in [
            ("pkg/a.py", true),
            ("./pkg/../pkg/a.py", true),
            ("pkg/A.py", false),
            ("Pkg/a.py", false),
        ] {
            assert_eq!(is_spelled(&root, rel), same, "{rel}");
        }
        let project = Project::new(&root);
        assert!(project.exists("pkg/a.py") && !project.exists("pkg/A.py"));
        assert!(project.has_folder("pkg") && !project.has_folder("PKG"));
        let _ = std::fs::remove_dir_all(&root);
    }
}
