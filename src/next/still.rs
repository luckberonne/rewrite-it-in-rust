//! Ways in which the program may still use a unit that no import and no build file names. Each only
//! takes a sign of the port back: the gate then says that nothing shows the port in use.

use crate::graph::paths::{dir_of, resolve};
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

/// The lines of a build file, those that a `\` continues joined and the spaces made one.
fn lines(text: &str) -> Vec<String> {
    let joined = text.replace("\\\r\n", " ").replace("\\\n", " ");
    joined
        .lines()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect()
}

/// Where `*.ending` starts in a line, when it names sources by it and not `*.c.orig`.
fn patterns<'a>(line: &'a str, pattern: &'a str) -> impl Iterator<Item = usize> + 'a {
    let part = |c: char| c.is_ascii_alphanumeric();
    line.match_indices(pattern)
        .map(|(at, _)| at)
        .filter(move |at| {
            let mut after = line[at + pattern.len()..].chars();
            match after.next() {
                Some('.') => !after.next().is_some_and(part),
                next => !next.is_some_and(part),
            }
        })
}

/// Can the pattern at `at` find `file`? The folder written before its `*` is counted from the one
/// of the build file. After a variable only what follows it is known, and a `find` or a `join(…)`
/// says the folder elsewhere.
fn reaches(line: &str, at: usize, build_file: &str, file: &str) -> bool {
    if ["-name", "join("].iter().any(|w| line.contains(w)) {
        return true;
    }
    let start = line[..at]
        .rfind([' ', '"', '\'', ',', '=', ';', ':'])
        .map_or(0, |i| i + 1);
    let mut written = &line[start..at];
    let mut deep = line.contains("GLOB_RECURSE") || line.contains("rglob");
    if let Some((before, _)) = written.split_once('*') {
        (written, deep) = (before, true);
    }
    let folder = dir_of(file);
    if written.contains('$') {
        let tail = written.rsplit([')', '}']).next().unwrap_or("");
        let tail = tail.trim_matches('/');
        // `$D/x`, or nothing but the variable: any folder.
        return tail.is_empty()
            || tail.contains('$')
            || folder == tail
            || folder.ends_with(&format!("/{tail}"))
            || deep;
    }
    let written = written.rsplit('(').next().unwrap_or(written);
    resolve(dir_of(build_file), written).is_some_and(|from| {
        folder == from || deep && (from.is_empty() || folder.starts_with(&format!("{from}/")))
    })
}

/// Does the build file take `file` by a pattern that it did not have at the pin, in a line that is
/// new or changed: `$(wildcard src/*.c)`? A pattern that was there already, or that looks in
/// another folder, says nothing about where the file went.
pub(super) fn takes_by_pattern(now: &str, before: &str, build_file: &str, file: &str) -> bool {
    let Some((_, ending)) = file.rsplit_once('.') else {
        return false;
    };
    let pattern = format!("*.{ending}");
    let before = lines(before);
    lines(now).iter().any(|line| {
        !before.contains(line)
            && !NOT_BUILT.iter().any(|w| line.contains(w))
            && patterns(line, &pattern).any(|at| reaches(line, at, build_file, file))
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
    fn a_new_pattern_that_reaches_the_file_takes_it() {
        let takes = |now: &str, file: &str| takes_by_pattern(now, "", "Makefile", file);
        assert!(takes("SRC = $(wildcard src/*.c)\n", "src/a.c"));
        assert!(takes("SRC = $(wildcard $(D)/*.c)\n", "src/a.c"));
        assert!(takes("SRC = $(wildcard \\\n\tsrc/**/*.c)\n", "src/x/a.c"));
        assert!(takes(
            "file(GLOB SRC ${CMAKE_CURRENT_SOURCE_DIR}/src/*.c)\n",
            "src/a.c"
        ));
        assert!(takes("file(GLOB SRC\n  *.c)\n", "a.c"));
        assert!(takes("sources = glob(\"src/*.c\")\n", "src/a.c"));
        for (other, file) in [
            ("TESTS = $(wildcard tests/*.c)\n", "src/a.c"),
            ("SRC_DOC = $(wildcard docs/examples/*.c)\n", "src/a.c"),
            ("file(GLOB TESTS tests/*.c)\n", "src/a.c"),
            ("clean:\n\trm -f *.c.bak *.o\n", "a.c"),
            ("\tfind . -name \"*.c.orig\" -delete\n", "src/a.c"),
            ("format:\n\tclang-format -i *.c\n", "a.c"),
        ] {
            assert!(!takes(other, file), "{other}");
        }
        // It was there at the pin, however it is spaced.
        let had = "lint:\n\tsplint src/*.c\n";
        assert!(!takes_by_pattern(had, had, "Makefile", "src/a.c"));
        assert!(takes_by_pattern(
            "SRC = *.c\n",
            had,
            "src/Makefile",
            "src/a.c"
        ));
    }
}
