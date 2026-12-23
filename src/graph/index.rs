//! The units of the project, and how to find the one that a path or a name means.

use super::paths::{common_prefix_len, file_name, strip_ext};
use super::{GraphFile, UnitNode, c, go};
use crate::lang::Lang;
use std::collections::{HashMap, HashSet};

/// Languages whose files with the same stem belong to one unit.
pub(super) fn family(lang: Lang) -> Lang {
    match lang {
        Lang::C | Lang::Cpp | Lang::ObjectiveC => Lang::C,
        Lang::JavaScript | Lang::TypeScript => Lang::JavaScript,
        other => other,
    }
}

/// A file that says its language in its first line instead of in its name.
fn is_loose_script(rel: &str) -> bool {
    !file_name(rel).contains('.')
}

/// Every unit, and how to find one by name or by one of its files.
pub(super) struct Index {
    pub units: Vec<UnitNode>,
    /// The name of each unit before telling apart those that share it.
    base_ids: Vec<String>,
    by_name: HashMap<(Lang, String), usize>,
    by_file: HashMap<String, usize>,
    /// File name -> full paths, sorted.
    by_file_name: HashMap<String, Vec<String>>,
}

impl Index {
    pub fn new(files: &[GraphFile]) -> Self {
        let sources = c::Sources::new(files);
        let mut index = Self {
            units: Vec::new(),
            base_ids: Vec::new(),
            by_name: HashMap::new(),
            by_file: HashMap::new(),
            by_file_name: HashMap::new(),
        };
        let mut taken: HashSet<String> = HashSet::new();
        for f in files {
            let id = match family(f.lang) {
                Lang::Go => go::unit_id(f.rel),
                Lang::C => sources.unit_id(f.rel),
                _ => strip_ext(f.rel).to_string(),
            };
            index.add(f, id, &mut taken);
        }
        for names in index.by_file_name.values_mut() {
            names.sort();
        }
        index
    }

    /// `src/foo.c` and `src/foo.h` are one unit; `src/foo.py` next to `src/foo.js` are two.
    fn add(&mut self, f: &GraphFile, id: String, taken: &mut HashSet<String>) {
        let next = self.units.len();
        // Nothing can import a script without extension: `bin/tool` and `bin/tool.py` are two.
        let key = if is_loose_script(f.rel) {
            format!("{id}\0")
        } else {
            id.clone()
        };
        let unit = *self.by_name.entry((family(f.lang), key)).or_insert(next);
        if unit == next {
            // Another language already has this name: keep the extension to tell them apart.
            let shown = if taken.insert(id.clone()) {
                id.clone()
            } else {
                f.rel.to_string()
            };
            taken.insert(shown.clone());
            self.base_ids.push(id);
            self.units.push(UnitNode {
                id: shown,
                lang: f.lang,
                files: Vec::new(),
                code: 0,
                deps: Vec::new(),
                refs: Vec::new(),
                used_by: 0,
                wave: 0,
                tangled: false,
                types: Vec::new(),
                vendored: Vec::new(),
                unresolved: Vec::new(),
                certain: true,
            });
        }
        self.units[unit].files.push(f.rel.to_string());
        self.units[unit].code += f.code;
        self.by_file.insert(f.rel.to_string(), unit);
        self.by_file_name
            .entry(file_name(f.rel).to_string())
            .or_default()
            .push(f.rel.to_string());
    }

    pub fn unit(&self, lang: Lang, id: &str) -> Option<usize> {
        self.by_name.get(&(family(lang), id.to_string())).copied()
    }

    /// The name of a unit by its path, even when another language shares it.
    pub fn base_id(&self, unit: usize) -> &str {
        &self.base_ids[unit]
    }

    pub fn file(&self, rel: &str) -> Option<usize> {
        self.by_file.get(rel).copied()
    }

    pub fn files_named(&self, name: &str) -> &[String] {
        self.by_file_name.get(name).map_or(&[], Vec::as_slice)
    }

    /// The candidate that shares the longest path with `from`.
    pub fn closest(&self, candidates: &[usize], from: &str) -> Option<usize> {
        candidates
            .iter()
            .copied()
            .max_by_key(|&c| common_prefix_len(&self.units[c].id, from))
    }
}

/// Units by any dotted ending of their path: `src/pkg/util.py` is `util`, `pkg.util`…
pub(super) struct SuffixIndex(HashMap<String, Vec<usize>>);

impl SuffixIndex {
    pub fn new(index: &Index, langs: &[Lang]) -> Self {
        let mut suffixes: HashMap<String, Vec<usize>> = HashMap::new();
        for (i, u) in index.units.iter().enumerate() {
            if !langs.contains(&u.lang) || u.files.iter().all(|f| is_loose_script(f)) {
                continue;
            }
            let dotted = index.base_ids[i].replace('/', ".");
            let dotted = dotted.strip_suffix(".__init__").unwrap_or(&dotted);
            let parts: Vec<&str> = dotted.split('.').collect();
            for start in 0..parts.len() {
                suffixes
                    .entry(parts[start..].join("."))
                    .or_default()
                    .push(i);
            }
        }
        Self(suffixes)
    }

    pub fn all(&self, dotted: &str) -> &[usize] {
        self.0.get(dotted).map_or(&[], Vec::as_slice)
    }
}
