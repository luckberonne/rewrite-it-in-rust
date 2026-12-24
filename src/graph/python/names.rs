//! The names that a module has once it is loaded, and where each one comes from.
//!
//! `from pkg import name` runs `pkg/__init__.py`, and nearly every package imports its own modules
//! there. Taking the import for a need of all of them makes one cycle of the whole package, when
//! the module wanted a helper, or a compiled extension that no source file here has.

use super::statements::Statement;
use std::collections::{BTreeMap, BTreeSet};

/// `from ..a.b import c`: the module, how many dots, and the name. No name: the module itself.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub module: String,
    pub level: usize,
    pub name: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Names {
    /// Written in this file.
    pub defined: BTreeSet<String>,
    /// Imported from somewhere else, under this name.
    pub imported: BTreeMap<String, Source>,
    /// `from .x import *`
    pub stars: Vec<Source>,
    /// It may have others that nobody can read: `__getattr__`, `globals()`…
    pub open: bool,
}

fn is_name(text: &str) -> bool {
    text.starts_with(|c: char| c.is_alphabetic() || c == '_')
        && text.chars().all(|c| c.is_alphanumeric() || c == '_')
}

/// The first name in `text`: `f` of `f(x)`, `K` of `K(Base)`.
fn first_name(text: &str) -> Option<String> {
    let text = text.trim_start();
    let end = text
        .find(|c: char| !c.is_alphanumeric() && c != '_')
        .unwrap_or(text.len());
    is_name(&text[..end]).then(|| text[..end].to_string())
}

impl Names {
    pub(super) fn read(statements: &[Statement]) -> Self {
        let mut names = Self::default();
        // The blocks around the statement, and whether they have names of their own.
        let mut blocks: Vec<(usize, bool)> = Vec::new();
        for s in statements {
            blocks.retain(|(indent, _)| *indent < s.indent);
            let inside = blocks.iter().any(|(_, scope)| *scope);
            if !inside {
                names.statement(&s.text);
            }
            if s.opens_block {
                let word = s.text.split_whitespace().next().unwrap_or_default();
                let scope = matches!(word, "def" | "class" | "async");
                blocks.push((s.indent, scope));
            }
        }
        names
    }

    fn statement(&mut self, text: &str) {
        let (word, rest) = text.split_once(char::is_whitespace).unwrap_or((text, ""));
        match word {
            "def" | "class" => self.define(first_name(rest)),
            "async" => self.define(rest.trim_start().strip_prefix("def").and_then(first_name)),
            "from" => self.from(rest),
            "import" => self.import(rest),
            // Cython has more ways to define than are worth reading.
            "cdef" | "cpdef" | "ctypedef" | "cimport" | "include" => self.open = true,
            _ => {
                let hidden = ["globals()", "sys.modules", "exec(", "lazy"];
                self.open |= hidden.iter().any(|h| text.contains(h));
                self.assignment(text);
            }
        }
    }

    fn define(&mut self, name: Option<String>) {
        if let Some(name) = name {
            // The function that Python asks for the names that are not there.
            self.open |= name == "__getattr__";
            self.defined.insert(name);
        }
    }

    /// `A = 1`, `A, B = f()`, `A = B = 1`, `A: int = 1`
    fn assignment(&mut self, text: &str) {
        let targets: Vec<&str> = text.split('=').collect();
        for target in &targets[..targets.len() - 1] {
            let target = target.split(':').next().unwrap_or_default();
            let all: Vec<&str> = target
                .split(',')
                .map(|t| t.trim_matches(|c: char| " ()[]*+-|&".contains(c)))
                .collect();
            // `f(a=1)` and `x.y = 1` give no name.
            if all.iter().all(|t| t.is_empty() || is_name(t)) {
                let given = all.into_iter().filter(|t| !t.is_empty());
                self.defined.extend(given.map(str::to_string));
            } else {
                break;
            }
        }
    }

    /// `a.b, c as d`
    fn import(&mut self, rest: &str) {
        for part in rest.split(',') {
            let words: Vec<&str> = part.split_whitespace().collect();
            let (name, module) = match words.as_slice() {
                [module, "as", name] => (*name, *module),
                [module] => {
                    let top = module.split('.').next().unwrap_or(module);
                    (top, top)
                }
                _ => continue,
            };
            let source = Source {
                module: module.to_string(),
                level: 0,
                name: None,
            };
            self.imported.insert(name.to_string(), source);
        }
    }

    /// `..a.b import c as d, e`
    fn from(&mut self, rest: &str) {
        let rest = rest.trim_start();
        let level = rest.chars().take_while(|c| *c == '.').count();
        let rest = &rest[level..];
        let Some((module, names)) = rest.split_once("import") else {
            return;
        };
        let source = |name: Option<&str>| Source {
            module: module.trim().to_string(),
            level,
            name: name.map(str::to_string),
        };
        for part in names.split([',', '(', ')']) {
            match part.split_whitespace().collect::<Vec<_>>().as_slice() {
                ["*"] => self.stars.push(source(None)),
                [name] | [name, "as", _] if !is_name(name) => {}
                [name] => {
                    self.imported
                        .insert((*name).to_string(), source(Some(name)));
                }
                [name, "as", other] => {
                    self.imported
                        .insert((*other).to_string(), source(Some(name)));
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::statements::statements;
    use super::*;

    #[test]
    fn reads_what_a_module_gives() {
        let src = "import os, a.b as c\nfrom .util import slug as s, Thing\nfrom .rest import *\n__version__ = '1'\nA, (B) = 1, 2\nC: int = 3\nx.y = 4\nf(k=1)\ntry:\n    from ._fast import go\nexcept ImportError:\n    def go(): pass\nclass K:\n    inner = 1\n    def m(self): local = 2\n";
        let n = Names::read(&statements(src));
        let defined: Vec<&str> = n.defined.iter().map(String::as_str).collect();
        assert_eq!(defined, ["A", "B", "C", "K", "__version__", "go"]);
        let imported: Vec<&str> = n.imported.keys().map(String::as_str).collect();
        assert_eq!(imported, ["Thing", "c", "go", "os", "s"]);
        assert_eq!(n.imported["s"].name.as_deref(), Some("slug"));
        assert_eq!((n.stars.len(), n.open), (1, false));
        let lazy = "def __getattr__(name):\n    return 1\n";
        assert!(Names::read(&statements(lazy)).open);
    }
}
