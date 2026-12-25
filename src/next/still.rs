//! Ways in which the program may still use a unit that no import and no build file names. Each only
//! takes a sign of the port back: the gate then says that nothing shows the port in use.

use crate::scan::{Unit, named_imports};
use regex::Regex;
use std::sync::OnceLock;

/// A load whose module is computed, by the language of the file: `require(path.join(dir, "leaf"))`.
fn computed_load(path: &str) -> Option<&'static Regex> {
    static JS: OnceLock<Regex> = OnceLock::new();
    static PY: OnceLock<Regex> = OnceLock::new();
    static PERL: OnceLock<Regex> = OnceLock::new();
    let (re, pattern) = match path.rsplit_once('.')?.1 {
        "js" | "jsx" | "ts" | "tsx" | "mjs" | "cjs" => (
            &JS,
            r#"\b(?:require(?:\.resolve)?|import)\s*\(\s*(?:[^'"\s)]|'[^'\n]*'\s*\+|"[^"\n]*"\s*\+)"#,
        ),
        "py" => (&PY, r"\b(?:import_module|__import__)\s*\("),
        "pl" | "pm" => (&PERL, r"\brequire\s+\$"),
        _ => return None,
    };
    Some(re.get_or_init(|| Regex::new(pattern).expect("a fixed pattern")))
}

/// Does the code of `path` load a module that it computes, and have the name of `file` in a string?
pub(super) fn loads_by_name(code: &str, path: &str, file: &str) -> bool {
    if !computed_load(path).is_some_and(|re| re.is_match(code)) {
        return false;
    }
    let stem = named_imports::without_ending(file);
    let stem = stem
        .strip_suffix("/__init__")
        .or_else(|| stem.strip_suffix("/index"))
        .unwrap_or(stem);
    let name = regex::escape(stem.rsplit('/').next().unwrap_or(stem));
    Regex::new(&format!(r#"['"`](?:[^'"`\n]*[/.:])?{name}(?:\.\w+)?['"`]"#))
        .is_ok_and(|re| re.is_match(code))
}

/// Lines of a build file that name files by a pattern to remove, format or index them.
const NOT_BUILT: &[&str] = &[
    "rm ",
    "$(RM)",
    "clang-format",
    "clang-tidy",
    "cppcheck",
    "ctags",
    "etags",
];

/// Does the text of a build file take sources by a pattern that fits this one: `$(wildcard *.c)`,
/// `file(GLOB … src/*.c)`? Which folder it looks in is often a variable, so it is not compared.
pub(super) fn takes_by_pattern(text: &str, file: &str) -> bool {
    file.rsplit_once('.').is_some_and(|(_, ending)| {
        let pattern = format!("*.{ending}");
        let takes = |line: &str| {
            line.match_indices(&pattern).any(|(at, _)| {
                !line[at + pattern.len()..].starts_with(|c: char| c.is_ascii_alphanumeric())
            })
        };
        text.lines()
            .any(|line| takes(line) && !NOT_BUILT.iter().any(|w| line.contains(w)))
    })
}

/// Does a unit of the program other than these depend on one of them? The scan follows the aliases
/// of `tsconfig.json` and the like, which the text of an import does not show.
pub(super) fn depended_on(units: &[Unit], ids: &[&str], is_caller: impl Fn(&str) -> bool) -> bool {
    units.iter().any(|u| {
        !ids.contains(&u.id.as_str())
            && u.depends_on.iter().any(|d| ids.contains(&d.as_str()))
            && u.files.iter().any(|f| is_caller(f))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pattern_that_takes_sources_is_not_one_that_cleans_them() {
        assert!(takes_by_pattern("SRC = $(wildcard src/*.c)\n", "src/a.c"));
        assert!(takes_by_pattern("file(GLOB SRC\n  *.c)\n", "a.c"));
        assert!(!takes_by_pattern("clean:\n\trm -f *.c.bak *.o\n", "a.c"));
        assert!(!takes_by_pattern("format:\n\tclang-format -i *.c\n", "a.c"));
    }
}
