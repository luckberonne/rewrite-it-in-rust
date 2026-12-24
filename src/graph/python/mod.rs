//! Python: `extract` reads the imports of a file and when each one runs, `resolve` finds the
//! module of this repository that it means.

mod names;
mod resolve;
mod statements;
mod stdlib;

pub use names::Names;
pub(super) use resolve::Resolver;

use super::RawImport;
use regex::Regex;
use statements::{Statement, statements};
use std::sync::LazyLock;

/// When an import runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// As soon as the module loads.
    Load,
    /// Inside a function: Python's way out of a cycle. The code still needs it to work.
    Later,
    /// Under `if TYPE_CHECKING:`: never.
    Never,
}

/// `import_module("pkg.mod")` and `__import__(name)`.
static DYNAMIC: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"\b(import_module|__import__)\s*\(\s*(?:["']([\w.]+)["']\s*([,)])|([^)]*))"#)
        .unwrap()
});

/// The imports of a file, and the names it gives to who imports it.
pub(super) fn extract(content: &str, out: &mut Vec<RawImport>) {
    let statements = statements(content);
    imports(&statements, out);
    let names = Names::read(&statements);
    if names != Names::default() {
        out.push(RawImport::PyNames(Box::new(names)));
    }
}

fn imports(statements: &[Statement], out: &mut Vec<RawImport>) {
    // The blocks around the current statement: how far they are indented, and when they run.
    let mut blocks: Vec<(usize, When)> = Vec::new();
    for statement in statements {
        blocks.retain(|(indent, _)| *indent < statement.indent);
        let when = blocks.last().map_or(When::Load, |(_, when)| *when);
        if statement.opens_block {
            blocks.push((statement.indent, block(&statement.text, when)));
        }
        read(statement, when, out);
    }
}

/// When the body of a compound statement runs.
fn block(header: &str, around: When) -> When {
    let words: Vec<&str> = header.split_whitespace().collect();
    match words.as_slice() {
        ["def", ..] | ["async", "def", ..] if around != When::Never => When::Later,
        ["if", condition]
            if condition
                .trim_matches(['(', ')'])
                .ends_with("TYPE_CHECKING") =>
        {
            When::Never
        }
        // Only when the file runs as a script.
        ["if", "__name__", ..] if around == When::Load => When::Later,
        _ => around,
    }
}

fn read(statement: &Statement, when: When, out: &mut Vec<RawImport>) {
    let text = statement.text.as_str();
    if let Some(modules) = keyword(text, "import").or_else(|| keyword(text, "cimport")) {
        out.extend(modules.split(',').filter_map(|part| {
            let module = part.split_whitespace().next()?;
            is_dotted(module).then(|| RawImport::Py {
                module: module.to_string(),
                names: Vec::new(),
                level: 0,
                when,
            })
        }));
    } else if let Some(rest) = keyword(text, "from") {
        out.extend(from_import(rest, when).into_iter().flatten());
    }
    // A string alone is documentation.
    if text.starts_with(['"', '\'']) || text.starts_with("def ") {
        return;
    }
    for call in DYNAMIC.captures_iter(text) {
        // `import_module(".x", package)` depends on `package`.
        let literal = call.get(2).filter(|m| !m.as_str().starts_with('.'));
        out.push(match literal {
            Some(module) => RawImport::Py {
                module: module.as_str().to_string(),
                names: Vec::new(),
                level: 0,
                when,
            },
            None => {
                let argument = call.get(4).or(call.get(2)).map_or("", |m| m.as_str());
                RawImport::Computed(format!("{}({})", &call[1], super::one_line(argument, 60)))
            }
        });
    }
}

/// What follows `word` when the statement starts with it.
fn keyword<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    text.strip_prefix(word)
        .filter(|rest| rest.starts_with(char::is_whitespace))
}

/// `..pkg.mod import a as b, (c)`: how many dots, the module, and the names as they are written.
/// The word `import` can be part of a module's name.
fn split_from(rest: &str) -> Option<(usize, &str, &str)> {
    let rest = rest.trim_start();
    let level = rest.chars().take_while(|c| *c == '.').count();
    let rest = rest[level..].trim_start();
    let end = rest
        .find(|c: char| c.is_whitespace() || c == '(')
        .unwrap_or(rest.len());
    let (module, names) = match &rest[..end] {
        "import" | "cimport" if level > 0 => ("", &rest[end..]),
        module => {
            let rest = rest[end..].trim_start();
            let names = rest
                .strip_prefix("import")
                .or_else(|| rest.strip_prefix("cimport"))?;
            (module, names)
        }
    };
    (level > 0 || is_dotted(module)).then_some((level, module, names))
}

fn from_import(rest: &str, when: When) -> Option<Vec<RawImport>> {
    let (level, module, names) = split_from(rest)?;
    let import = |names: Vec<String>| RawImport::Py {
        module: module.to_string(),
        names,
        level,
        when,
    };
    // Each name is a module or something in one, so each is an import of its own.
    let mut imports: Vec<RawImport> = names
        .split([',', '(', ')'])
        .filter_map(|name| name.split_whitespace().next())
        .filter(|name| is_dotted(name))
        .map(|name| import(vec![name.to_string()]))
        .collect();
    if imports.is_empty() {
        imports.push(import(Vec::new()));
    }
    Some(imports)
}

fn is_dotted(module: &str) -> bool {
    !module.is_empty()
        && module
            .chars()
            .all(|c| c.is_alphanumeric() || c == '_' || c == '.')
}

#[cfg(test)]
mod tests {
    use super::*;

    fn imports(src: &str) -> Vec<(String, Vec<String>, usize, When)> {
        let mut out = Vec::new();
        super::imports(&statements(src), &mut out);
        out.into_iter()
            .map(|import| match import {
                RawImport::Py {
                    module,
                    names,
                    level,
                    when,
                } => (module, names, level, when),
                other => (other.written(), Vec::new(), 99, When::Load),
            })
            .collect()
    }

    fn py(
        module: &str,
        names: &[&str],
        level: usize,
        when: When,
    ) -> (String, Vec<String>, usize, When) {
        let names = names.iter().map(|n| n.to_string()).collect();
        (module.to_string(), names, level, when)
    }

    #[test]
    fn reads_every_form() {
        let src = "import os, json as j\nfrom .util import slug, Thing as T\nfrom ..core import (a, # one\n b,\n)\nfrom pkg.mod import *\nfrom . import x; import y\nfrom a import b, \\\n  c\nfrom .c cimport d\n";
        let load = When::Load;
        assert_eq!(
            imports(src),
            [
                py("os", &[], 0, load),
                py("json", &[], 0, load),
                py("util", &["slug"], 1, load),
                py("util", &["Thing"], 1, load),
                py("core", &["a"], 2, load),
                py("core", &["b"], 2, load),
                py("pkg.mod", &[], 0, load),
                py("", &["x"], 1, load),
                py("y", &[], 0, load),
                py("a", &["b"], 0, load),
                py("a", &["c"], 0, load),
                py("c", &["d"], 1, load),
            ]
        );
    }

    #[test]
    fn knows_when_an_import_runs() {
        let src = "try:\n    import fast\nexcept ImportError:\n    import slow\nif typing.TYPE_CHECKING:\n    from a import B\nelse:\n    B = None\n    import c\nclass K:\n    import d\n    async def f(self):\n        if x: import e\n\n        import f\n    import g\nif __name__ == '__main__':\n    import h\nif TYPE_CHECKING: import i\n";
        let got: Vec<(String, When)> = imports(src).into_iter().map(|i| (i.0, i.3)).collect();
        let expected = [
            ("fast", When::Load),
            ("slow", When::Load),
            ("a", When::Never),
            ("c", When::Load),
            ("d", When::Load),
            ("e", When::Later),
            ("f", When::Later),
            ("g", When::Load),
            ("h", When::Later),
            ("i", When::Never),
        ];
        assert_eq!(got, expected.map(|(m, w)| (m.to_string(), w)));
    }

    #[test]
    fn text_is_not_code() {
        let src = "\"\"\"Use it:\n\nimport a\n    from b import c\n\"\"\"\nx = '''\nimport d\n'''  # import e\nfoo(\"\"\"\nimport f\n\"\"\")\nimportant = 1\nfrom_x = 2\nyield_from = lambda: 1\n";
        assert_eq!(imports(src), []);
    }

    #[test]
    fn keeps_what_only_running_the_code_can_tell() {
        let src = "a = importlib.import_module('pkg.mod')\ndef f(name):\n    return __import__(name)\nb = import_module(f\"x.{name}\")\nc = import_module('.y', __package__)\ndef import_module(name): pass\n";
        assert_eq!(
            imports(src),
            [
                py("pkg.mod", &[], 0, When::Load),
                py("__import__(name)", &[], 99, When::Load),
                py("import_module(f\"x.{name}\")", &[], 99, When::Load),
                py("import_module(.y)", &[], 99, When::Load),
            ]
        );
    }
}
