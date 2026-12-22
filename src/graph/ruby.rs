//! Ruby: `require_relative`, and `require` of a file under `lib/`.

use super::paths::{dir_of, join, normalize_path};
use super::{Index, RawImport};
use crate::lang::Lang;
use regex::Regex;
use std::sync::LazyLock;

/// `require 'mylib/thing'`, resolved against `lib/`.
static RUBY_REQUIRE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*require\s*\(?\s*['"]([^'"]+)['"]"#).unwrap());
static RUBY_REL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"require_relative\s*\(?\s*['"]([^'"]+)['"]"#).unwrap());

pub(super) fn extract(content: &str, out: &mut Vec<RawImport>) {
    for c in RUBY_REL.captures_iter(content) {
        out.push(RawImport::RubyRel(c[1].to_string()));
    }
    for c in RUBY_REQUIRE.captures_iter(content) {
        out.push(RawImport::RubyLib(c[1].to_string()));
    }
}

pub(super) fn resolve_relative(index: &Index, from: &str, spec: &str) -> Option<usize> {
    let joined = normalize_path(&join(dir_of(from), spec));
    index.unit(Lang::Ruby, joined.strip_suffix(".rb").unwrap_or(&joined))
}

pub(super) fn resolve_lib(index: &Index, spec: &str) -> Option<usize> {
    index.unit(Lang::Ruby, &normalize_path(&format!("lib/{spec}")))
}
