//! How much of a project its GUI is. A small web front end in a corner of a large repository
//! says little about the rest of it.

use crate::deps::DepHit;
use crate::graph::dir_of;
use crate::lang;

/// UI files of the web, whose package says which part of the repository they belong to.
pub(super) const WEB_UI_EXTS: &[&str] = &["vue", "svelte", "tsx", "jsx"];

/// GUI libraries of the web. Desktop toolkits count however little code uses them.
const WEB_GUI: &[&str] = &[
    "react",
    "react-dom",
    "vue",
    "svelte",
    "@angular/core",
    "solid-js",
    "preact",
    "next",
    "nuxt",
];

/// Below this share of the source, in percent of the bytes, a web front end is a corner.
const MINOR: u64 = 5;

/// A file that is product code or a UI file, by its path and size.
pub(super) struct Part<'a> {
    pub rel: &'a str,
    pub bytes: u64,
    pub web_ui: bool,
}

/// Is all the GUI code web code in sub-packages that hold under `MINOR` percent of the source?
/// `hits` are the GUI dependencies; `parts` every non-test source file and web UI file.
pub(super) fn is_minor(hits: &[&DepHit], parts: &[Part]) -> bool {
    // A front end declared by the root package is the project's own.
    let in_sub_packages = hits
        .iter()
        .all(|h| WEB_GUI.contains(&h.name.as_str()) && !dir_of(&h.source).is_empty());
    if !in_sub_packages {
        return false;
    }
    let dirs: Vec<String> = hits
        .iter()
        .map(|h| format!("{}/", dir_of(&h.source)))
        .collect();
    let product = |p: &&Part| !lang::is_test_path(p.rel) && !super::classify::is_aux_path(p.rel);
    let gui: u64 = parts
        .iter()
        .filter(product)
        .filter(|p| p.web_ui || dirs.iter().any(|d| p.rel.starts_with(d)))
        .map(|p| p.bytes)
        .sum();
    // The same files make up both sides: fixtures must not make a front end look small.
    let all: u64 = parts.iter().filter(product).map(|p| p.bytes).sum();
    all > 0 && gui * 100 < all * MINOR
}
