//! Go: a unit is a package, that is, a directory.

use super::paths::{dir_of, join, normalize_path};
use super::{Index, RawImport};
use crate::lang::Lang;
use regex::Regex;
use std::sync::LazyLock;

static GO_SINGLE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*import\s+(?:[\w.]+\s+)?"([^"]+)""#).unwrap());
static GO_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?ms)^\s*import\s*\((.*?)\)").unwrap());
static QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new(r#""([^"]+)""#).unwrap());

pub(super) fn extract(content: &str, out: &mut Vec<RawImport>) {
    for c in GO_SINGLE.captures_iter(content) {
        out.push(RawImport::Go(c[1].to_string()));
    }
    for block in GO_BLOCK.captures_iter(content) {
        for q in QUOTED.captures_iter(&block[1]) {
            out.push(RawImport::Go(q[1].to_string()));
        }
    }
}

fn package_id(dir: &str) -> String {
    if dir.is_empty() {
        "./*.go".to_string()
    } else {
        format!("{dir}/*.go")
    }
}

pub(super) fn unit_id(rel: &str) -> String {
    package_id(dir_of(rel))
}

/// `modules` = (module path, directory) from the go.mod files.
pub(super) fn resolve(index: &Index, modules: &[(String, String)], path: &str) -> Option<usize> {
    modules.iter().find_map(|(module, dir)| {
        let rest = if path == module {
            ""
        } else {
            path.strip_prefix(module.as_str())?.strip_prefix('/')?
        };
        let package = normalize_path(&join(dir, rest));
        index.unit(Lang::Go, &package_id(&package))
    })
}
