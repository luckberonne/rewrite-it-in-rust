//! C, C++ and Objective-C: a header and its implementation file are one unit.

use super::paths::{common_prefix_len, dir_of, file_name, join, normalize_path, strip_ext};
use super::{GraphFile, Index, RawImport};
use crate::lang::Lang;
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

static C_INCLUDE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*#\s*(?:include|import)\s*"([^"]+)""#).unwrap());
static C_SYS_INCLUDE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*#\s*(?:include|import)\s*<([^>]+)>").unwrap());

pub(super) fn extract(content: &str, out: &mut Vec<RawImport>) {
    for c in C_INCLUDE.captures_iter(content) {
        out.push(RawImport::Include(c[1].to_string()));
    }
    for c in C_SYS_INCLUDE.captures_iter(content) {
        out.push(RawImport::SysInclude(c[1].to_string()));
    }
}

fn is_c_header(rel: &str) -> bool {
    matches!(
        rel.rsplit('.').next(),
        Some("h" | "hpp" | "hh" | "hxx" | "inl" | "ipp" | "tpp")
    )
}

/// Which implementation file each header belongs to.
#[derive(Default)]
pub(super) struct Sources {
    /// Implementation files, without the extension.
    ids: HashSet<String>,
    by_stem: HashMap<String, Vec<String>>,
}

impl Sources {
    pub(super) fn new(files: &[GraphFile]) -> Self {
        let mut sources = Self::default();
        for f in files {
            if matches!(f.lang, Lang::C | Lang::Cpp | Lang::ObjectiveC) && !is_c_header(f.rel) {
                let id = strip_ext(f.rel).to_string();
                sources
                    .by_stem
                    .entry(file_name(&id).to_string())
                    .or_default()
                    .push(id.clone());
                sources.ids.insert(id);
            }
        }
        sources
    }

    pub(super) fn unit_id(&self, rel: &str) -> String {
        let own = strip_ext(rel).to_string();
        if !is_c_header(rel) || self.ids.contains(&own) {
            return own;
        }
        match self.by_stem.get(file_name(&own)) {
            Some(c) if c.len() == 1 => c[0].clone(),
            _ => own,
        }
    }
}

/// `#include "spec"`: next to the file that includes it, or anywhere in the project.
pub(super) fn resolve(index: &Index, from: &str, spec: &str) -> Option<usize> {
    let joined = normalize_path(&join(dir_of(from), spec));
    index
        .file(&joined)
        .or_else(|| resolve_by_suffix(index, from, spec))
}

/// The file whose path ends with `spec`, and the closest one to `from` when there are several.
pub(super) fn resolve_by_suffix(index: &Index, from: &str, spec: &str) -> Option<usize> {
    let suffix = format!("/{spec}");
    let path = index
        .files_named(file_name(spec))
        .iter()
        .filter(|p| p.as_str() == spec || p.ends_with(&suffix))
        .max_by_key(|p| common_prefix_len(p, from))?;
    index.file(path)
}
