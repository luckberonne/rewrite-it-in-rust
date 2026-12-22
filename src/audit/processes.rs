//! Where the code starts another process, whatever name `Command` was imported under.

use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;

static RE_USE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\buse\s+([^;]+);").unwrap());
static RE_TYPE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\btype\s+(\w+)\s*=\s*([\w:]+)\s*;").unwrap());
/// `Command::new`, called or passed on (`map(Command::new)`), with what qualifies it.
static RE_NEW: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:\b(\w+)::)?\b(\w+)::new\b").unwrap());
/// Processes that start without a `Command`.
static RE_SPAWN: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\bcmd!\s*\(|\blibc::(?:system|popen|posix_spawnp?|exec[lv]\w*)\b").unwrap()
});

/// One leaf of a `use` tree: `std::process::{self as p, Command}` has two.
struct Import {
    path: Vec<String>,
    name: String,
}

/// Flatten the `use` tree `tree`, found under `prefix`.
fn flatten(tree: &str, prefix: &[String], out: &mut Vec<Import>) {
    let tree = tree.trim();
    if let Some((before, group)) = tree.split_once('{') {
        let mut prefix = prefix.to_vec();
        prefix.extend(segments(before));
        let group = group.trim_end().strip_suffix('}').unwrap_or(group);
        let (mut open, mut start) = (0usize, 0);
        for (i, b) in group.bytes().enumerate() {
            match b {
                b'{' => open += 1,
                b'}' => open = open.saturating_sub(1),
                b',' if open == 0 => {
                    flatten(&group[start..i], &prefix, out);
                    start = i + 1;
                }
                _ => {}
            }
        }
        return flatten(&group[start..], &prefix, out);
    }
    let mut words = tree.split_whitespace();
    let mut path = prefix.to_vec();
    path.extend(segments(words.next().unwrap_or("")));
    if path.last().is_some_and(|last| last == "self") {
        path.pop();
    }
    let alias = words.nth(1).map(str::to_string);
    if let Some(name) = alias.or_else(|| path.last().cloned()) {
        out.push(Import { path, name });
    }
}

fn segments(path: &str) -> impl Iterator<Item = String> + '_ {
    path.split("::")
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty())
}

/// `std::process`, `tokio::process`, `async_process`…
fn is_process_module(name: &str) -> bool {
    name == "process" || name.ends_with("_process")
}

/// Whether a path stays in the crate, so what it names was imported by another file.
fn is_local(path: &[String]) -> bool {
    path.first()
        .is_some_and(|root| matches!(root.as_str(), "crate" | "super" | "self"))
}

/// The names that reach a process `Command` in one file.
#[derive(Default)]
pub(super) struct Names {
    /// `Command` itself or what it was renamed to.
    types: HashSet<String>,
    /// Modules that hold it: `process`, or `p` after `use std::process as p`.
    modules: HashSet<String>,
    /// Names that come from other crates: with `use clap::Command`, `Command` starts nothing.
    others: HashSet<String>,
}

impl Names {
    /// The names of a file, given those of the rest of the project: `use super::*` brings in what
    /// the parent module imported.
    pub(super) fn of(code: &str, project: &Names) -> Names {
        let mut imports = Vec::new();
        for c in RE_USE.captures_iter(code) {
            flatten(&c[1], &[], &mut imports);
        }
        let mut names = Names::default();
        for i in &imports {
            if i.path.last().is_some_and(|m| is_process_module(m)) {
                names.modules.insert(i.name.clone());
            }
        }
        for i in &imports {
            let [.., module, item] = i.path.as_slice() else {
                continue;
            };
            if names.is_module(module) && item == "Command" {
                names.types.insert(i.name.clone());
            } else if names.is_module(module) && item == "*" {
                names.types.insert("Command".to_string());
            } else if !is_local(&i.path) {
                names.others.insert(i.name.clone());
            } else if item == "*" {
                names.types.extend(project.types.iter().cloned());
            } else if project.types.contains(item) {
                names.types.insert(i.name.clone());
            }
        }
        for c in RE_TYPE.captures_iter(code) {
            let mut path = c[2].rsplit("::");
            let (item, module) = (path.next().unwrap_or(""), path.next());
            if names.is_command(module, item) {
                names.types.insert(c[1].to_string());
            }
        }
        names
    }

    /// The names a whole project gives to `Command`, without those that also mean something else.
    pub(super) fn of_project<'a>(files: impl Iterator<Item = &'a str>) -> Names {
        let mut all = Names::default();
        for code in files {
            let names = Names::of(code, &Names::default());
            all.types.extend(names.types);
            all.others.extend(names.others);
        }
        all.types.retain(|name| !all.others.contains(name));
        all
    }

    fn is_module(&self, name: &str) -> bool {
        is_process_module(name) || self.modules.contains(name)
    }

    fn is_command(&self, module: Option<&str>, item: &str) -> bool {
        match module {
            Some(m) if self.is_module(m) => item == "Command",
            // clap's builder starts nothing.
            Some("clap") => false,
            _ => self.types.contains(item),
        }
    }
}

/// The lines (from 1) that start another process.
pub(super) fn spawns(code: &str, project: &Names) -> Vec<usize> {
    let names = Names::of(code, project);
    let starts = |line: &str| {
        RE_SPAWN.is_match(line)
            || RE_NEW
                .captures_iter(line)
                .any(|c| names.is_command(c.get(1).map(|m| m.as_str()), &c[2]))
    };
    code.lines()
        .enumerate()
        .filter(|(_, line)| starts(line))
        .map(|(i, _)| i + 1)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::super::audit_source;
    use super::*;

    #[test]
    fn finds_code_that_starts_processes() {
        let lines = |path: &str, src: &str| audit_source(path, src).spawns;
        let port = "use std::process::{self, Command};\nfn main() {\n    Command::new(\"python3\").arg(\"legacy.py\");\n}\n#[cfg(test)]\nmod t { fn a() { Command::new(\"x\"); } }\n";
        assert_eq!(lines("src/main.rs", port), [3]);
        assert_eq!(lines("build.rs", port), [0usize; 0]);
        assert_eq!(lines("crates/a/build.rs", port), [0usize; 0]);
        assert_eq!(lines("src/build.rs", port), [3]);
        assert_eq!(
            lines(
                "src/a.rs",
                "fn f() { tokio::process::Command::new(p); }\nfn g() { cmd!(sh, \"ls\"); }\nfn h() { unsafe { libc::execvp(a, b) }; }"
            ),
            [1, 2, 3]
        );
        for import in ["use std::process::*;", "use async_process::Command;"] {
            let src = format!("{import}\nfn f() {{ Command::new(p); }}\n");
            assert_eq!(lines("src/a.rs", &src), [2], "{import}");
        }
        // clap's builder, a comment and a string.
        let clap = "use clap::Command;\nfn f() { Command::new(\"app\"); } // process::Command\nconst S: &str = \"process::Command\";\n";
        assert_eq!(lines("src/cli.rs", clap), [0usize; 0]);
    }

    #[test]
    fn a_renamed_command_is_still_a_command() {
        for (import, call) in [
            ("use std::process::Command as Cmd;", "Cmd::new(p)"),
            (
                "use std::{io, process::{self, Command as Cmd, Stdio}};",
                "Cmd::new(p)",
            ),
            ("use std::process as os;", "os::Command::new(p)"),
            ("use std::process::{self as os};", "os::Command::new(p)"),
            (
                "use std::process as os;\nuse os::Command as Cmd;",
                "Cmd::new(p)",
            ),
            ("use async_process as ap;", "ap::Command::new(p)"),
            ("type Cmd = std::process::Command;", "Cmd::new(p)"),
            (
                "use std::process::Command;\npub type Cmd = Command;",
                "Cmd::new(p)",
            ),
            ("use std::process::Command;", "names.map(Command::new)"),
            ("", "::std::process::Command::new(p)"),
        ] {
            let src = format!("{import}\nfn f() {{\n {call}\n}}\n");
            let line = src.lines().count() - 1;
            assert_eq!(audit_source("a.rs", &src).spawns, [line], "{import} {call}");
        }
    }

    #[test]
    fn a_command_that_starts_nothing_is_not_counted() {
        for src in [
            "use clap::Command as Cmd;\nfn f() { Cmd::new(p); }",
            // Both in one file: only one of them starts a process.
            "use std::process::Command as Proc;\nuse clap::Command;\nfn f() { Command::new(p); }",
            "use std::process::Command;\nfn f() { clap::Command::new(p); }",
            "use crate::redis::Command;\nfn f() { Command::new(p); }",
            "use std::process::exit;\nfn f() { Command::new(p); Commander::new(q); }",
        ] {
            assert_eq!(audit_source("a.rs", src).spawns, [0usize; 0], "{src}");
        }
    }

    #[test]
    fn a_command_imported_in_another_file_is_found() {
        let all = |files: &[&str]| -> Vec<usize> {
            let project = Names::of_project(files.iter().copied());
            files.iter().map(|f| spawns(f, &project).len()).collect()
        };
        let parent = "use std::process::Command;\nmod run;\n";
        let glob = "use super::*;\nfn f() { Command::new(p); }\n";
        assert_eq!(all(&[parent, glob]), [0, 1]);
        let sys = "pub use std::process::Command as Cmd;\n";
        let named = "use crate::sys::Cmd as C;\nfn f() { C::new(p); }\n";
        assert_eq!(all(&[sys, named]), [0, 1]);
        // When the project also uses clap's `Command`, a glob does not say which one it brings.
        assert_eq!(all(&[parent, glob, "use clap::Command;\n"]), [0, 0, 0]);
    }
}
