//! Scripts that say what they are in their first line instead of in their name.

use crate::lang::Lang;
use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Enough for the interpreter: Linux itself reads no more than this.
const MAX_LINE: u64 = 256;

/// The language of a file without extension. Reads the first line and nothing else.
pub fn sniff(path: &Path) -> Option<Lang> {
    let mut start = Vec::new();
    let mut file = File::open(path).ok()?.take(2);
    file.read_to_end(&mut start).ok()?;
    if start != b"#!" {
        return None;
    }
    file.set_limit(MAX_LINE);
    file.read_to_end(&mut start).ok()?;
    let line = start.split(|&b| b == b'\n').next()?;
    from_line(std::str::from_utf8(line).ok()?)
}

/// `#!/usr/bin/env -S python3 -u` -> Python.
pub fn from_line(line: &str) -> Option<Lang> {
    let mut words = line.strip_prefix("#!")?.split_whitespace();
    let mut program = base_name(words.next()?);
    if program == "env" {
        // Options, then `NAME=value` settings, then the program.
        loop {
            let word = words.next()?;
            let inline = word
                .strip_prefix("--split-string=")
                .or_else(|| word.strip_prefix("-S").filter(|rest| !rest.is_empty()));
            if let Some(inline) = inline {
                program = base_name(inline);
                break;
            }
            match word {
                // These take a value of their own.
                "-u" | "--unset" | "-C" | "--chdir" => {
                    words.next();
                }
                _ if word.starts_with('-') || word.contains('=') => {}
                _ => {
                    program = base_name(word);
                    break;
                }
            }
        }
    }
    if program == "busybox" {
        program = base_name(words.next()?);
    }
    interpreter(program)
}

fn base_name(path: &str) -> &str {
    let name = path.rsplit(['/', '\\']).next().unwrap_or(path);
    name.strip_suffix(".exe").unwrap_or(name)
}

fn interpreter(program: &str) -> Option<Lang> {
    // `python3.12`, `lua5.4`, `ruby-3.3`, `node20`: the version is not part of the name.
    let name = program
        .trim_end_matches(|c: char| c.is_ascii_digit() || matches!(c, '.' | '-'))
        .to_ascii_lowercase();
    Some(match name.as_str() {
        "sh" | "bash" | "dash" | "ash" | "zsh" | "ksh" | "mksh" => Lang::Shell,
        // `uv run --script` and `pipx run` only run Python.
        "python" | "pythonw" | "pypy" | "uv" | "pipx" => Lang::Python,
        "node" | "nodejs" => Lang::JavaScript,
        "deno" | "bun" | "tsx" | "ts-node" => Lang::TypeScript,
        "ruby" | "jruby" => Lang::Ruby,
        "perl" => Lang::Perl,
        "tclsh" | "wish" | "expect" => Lang::Tcl,
        "php" => Lang::Php,
        "lua" | "luajit" => Lang::Lua,
        "rscript" => Lang::R,
        "julia" => Lang::Julia,
        "groovy" => Lang::Groovy,
        "elixir" => Lang::Elixir,
        "escript" => Lang::Erlang,
        "runghc" | "runhaskell" => Lang::Haskell,
        "ocaml" => Lang::OCaml,
        "scala" => Lang::Scala,
        "swift" => Lang::Swift,
        "crystal" => Lang::Crystal,
        "rust-script" => Lang::Rust,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_interpreter() {
        for (line, lang) in [
            ("#!/bin/sh", Lang::Shell),
            ("#! /bin/bash -eu", Lang::Shell),
            ("#!/usr/bin/env bash\r", Lang::Shell),
            ("#!/bin/busybox sh", Lang::Shell),
            ("#!/usr/bin/python", Lang::Python),
            ("#!/usr/local/bin/python3.12 -E", Lang::Python),
            ("#!/usr/bin/env python3", Lang::Python),
            ("#!/usr/bin/env -S python3 -u", Lang::Python),
            ("#!/usr/bin/env -Spython3 -u", Lang::Python),
            ("#!/usr/bin/env --split-string=python3 -u", Lang::Python),
            ("#!/usr/bin/env -S PYTHONPATH=. python3", Lang::Python),
            ("#!/usr/bin/env -i -u HOME LANG=C perl", Lang::Perl),
            ("#!/usr/bin/env -S uv run --script", Lang::Python),
            ("#!/usr/bin/env node", Lang::JavaScript),
            ("#!/usr/bin/env -S deno run --allow-net", Lang::TypeScript),
            ("#!/usr/bin/lua5.4", Lang::Lua),
            ("#!/usr/bin/env ruby3.3", Lang::Ruby),
            ("#!/usr/bin/env tclsh8.6", Lang::Tcl),
            ("#!/usr/bin/env Rscript", Lang::R),
            ("#!/usr/bin/env rust-script", Lang::Rust),
        ] {
            assert_eq!(from_line(line), Some(lang), "{line}");
        }
    }

    #[test]
    fn leaves_the_rest_alone() {
        for line in [
            "",
            "#!",
            "#! ",
            "#!/usr/bin/env",
            "#!/usr/bin/env -S",
            "#!/usr/bin/make -f",
            "#!/usr/bin/awk -f",
            "#!@PYTHON@",
            "# /bin/sh",
            "/bin/sh",
        ] {
            assert_eq!(from_line(line), None, "{line}");
        }
    }
}
