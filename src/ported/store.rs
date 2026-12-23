//! `riir.ported.toml`: which originals each Rust file or module was ported from, and what they
//! were then.
//!
//! The file sits next to `riir.toml` and is committed, not kept under `.riir/`: that folder holds
//! what one machine measured (history, failures) and the skill suggests ignoring it, but this is
//! a fact about the project that CI and every colleague need. It is written the same way every
//! time (units sorted by their Rust path, files sorted by path, one line each), so two branches
//! that port different units merge without a conflict.

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::{Component, Path};

/// Where the units live, inside the project.
pub const FILE: &str = "riir.ported.toml";

const HEADER: &str = "# Written by `cargo riir ported add`. Commit it. `cargo riir status --drift` fails when an\n\
                      # original below changed after it was ported.\n";

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ported {
    #[serde(default, rename = "unit")]
    pub units: Vec<Unit>,
}

/// A Rust file or module, and the original files it was ported from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Unit {
    /// Path of the Rust side, relative to the project, with `/`.
    pub rust: String,
    /// Original file (relative to the project, with `/`) and its SHA-256 when it was ported.
    pub originals: BTreeMap<String, String>,
}

impl Ported {
    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join(FILE);
        let text = match std::fs::read_to_string(&path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Self::default()),
            Err(e) => return Err(e).with_context(|| format!("cannot read {}", path.display())),
        };
        toml::from_str(&text)
            .with_context(|| format!("{}: not a list of ported units", path.display()))
    }

    pub fn save(&mut self, dir: &Path) -> Result<()> {
        self.units.sort_by(|a, b| a.rust.cmp(&b.rust));
        let body = toml::to_string(self)?;
        let path = dir.join(FILE);
        std::fs::write(&path, format!("{HEADER}\n{body}"))
            .with_context(|| format!("cannot write {}", path.display()))
    }

    /// Add the unit, or replace the one that has the same Rust side. Tells whether it replaced one.
    pub fn put(&mut self, unit: Unit) -> bool {
        match self.units.iter_mut().find(|u| u.rust == unit.rust) {
            Some(old) => {
                *old = unit;
                true
            }
            None => {
                self.units.push(unit);
                false
            }
        }
    }

    pub fn remove(&mut self, rust: &str) -> bool {
        let before = self.units.len();
        self.units.retain(|u| u.rust != rust);
        self.units.len() != before
    }
}

/// `path` as the file stores it: relative to `dir`, with `/`, and never leaving it. The path
/// has to exist, since `..` and links are settled by the file system.
pub fn relative(dir: &Path, path: &Path) -> Result<String> {
    let root = std::fs::canonicalize(dir)
        .with_context(|| format!("no such directory: {}", dir.display()))?;
    let full =
        std::fs::canonicalize(path).with_context(|| format!("no such file: {}", path.display()))?;
    let Ok(inside) = full.strip_prefix(&root) else {
        bail!(
            "{} is outside the project {}",
            path.display(),
            dir.display()
        );
    };
    Ok(slashed(inside))
}

/// Like [`relative`] for a path that may be gone (a Rust file that moved): what was typed, cleaned up.
pub fn relative_or_typed(dir: &Path, path: &Path) -> String {
    relative(dir, path).unwrap_or_else(|_| {
        let parts: Vec<_> = path
            .components()
            .filter(|c| !matches!(c, Component::CurDir))
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        parts.join("/")
    })
}

fn slashed(path: &Path) -> String {
    let parts: Vec<_> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(rust: &str, files: &[(&str, &str)]) -> Unit {
        Unit {
            rust: rust.into(),
            originals: files
                .iter()
                .map(|(p, h)| (p.to_string(), h.to_string()))
                .collect(),
        }
    }

    #[test]
    fn writes_the_same_text_whatever_the_order() {
        let (a, b) = (
            unit("src/a.rs", &[("c/a.c", "1"), ("c/a.h", "2")]),
            unit("src/b.rs", &[("c/b.c", "3")]),
        );
        let mut one = Ported {
            units: vec![b.clone(), a.clone()],
        };
        let mut two = Ported { units: vec![a, b] };
        let (d1, d2) = (
            std::env::temp_dir().join("riir-ported-one"),
            std::env::temp_dir().join("riir-ported-two"),
        );
        for d in [&d1, &d2] {
            std::fs::create_dir_all(d).unwrap();
        }
        one.save(&d1).unwrap();
        two.save(&d2).unwrap();
        let text = std::fs::read_to_string(d1.join(FILE)).unwrap();
        assert_eq!(text, std::fs::read_to_string(d2.join(FILE)).unwrap());
        assert!(text.find("src/a.rs") < text.find("src/b.rs"));
        assert!(
            text.contains("\"c/a.c\" = \"1\"\n\"c/a.h\" = \"2\"\n"),
            "{text}"
        );
        let again: Ported = toml::from_str(&text).unwrap();
        assert_eq!(again.units, one.units);
    }

    #[test]
    fn adding_a_unit_twice_replaces_it() {
        let mut p = Ported::default();
        assert!(!p.put(unit("src/a.rs", &[("c/a.c", "1")])));
        assert!(p.put(unit("src/a.rs", &[("c/a.c", "2")])));
        assert_eq!(p.units.len(), 1);
        assert_eq!(p.units[0].originals["c/a.c"], "2");
        assert!(p.remove("src/a.rs") && !p.remove("src/a.rs"));
    }
}
