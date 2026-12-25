//! An output that holds the path of the original's own file: `$0` in a usage line, Perl's
//! ` at <script> line N`.
//!
//! A port cannot print that path: `audit` fails one that names the original. Said before the pin,
//! it is one `[[diff.replace]]`; found at the gate, it takes a person to change the contract.

use super::compare::prepare;
use super::exec::{RunOutput, at};
use super::fresh::fixture_of;
use super::mask::Side;
use super::{CaseSpec, DiffOptions};
use regex::Regex;
use std::io::Read;
use std::path::Path;
use std::sync::OnceLock;

/// The name of a program without folder, `.exe` and version: `/usr/bin/python3.12` is `python`.
fn name(word: &str) -> &str {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    let name = name.strip_suffix(".exe").unwrap_or(name);
    name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.')
}

fn words(command: &str) -> impl Iterator<Item = &str> {
    command
        .split_whitespace()
        .map(|w| w.trim_matches(['\'', '"']))
}

pub(super) fn names_perl(command: &str) -> bool {
    words(command).any(|w| name(w) == "perl")
}

fn is_interpreter(word: &str) -> bool {
    matches!(
        name(word),
        "python"
            | "pypy"
            | "node"
            | "nodejs"
            | "deno"
            | "bun"
            | "perl"
            | "ruby"
            | "java"
            | "sh"
            | "bash"
            | "dash"
            | "zsh"
    )
}

/// A script by its ending, or by a first line that says who runs it.
fn is_script(path: &Path) -> bool {
    let coded = path.extension().and_then(|e| e.to_str()).is_some_and(|e| {
        matches!(
            e,
            "py" | "js" | "mjs" | "cjs" | "ts" | "pl" | "rb" | "sh" | "php" | "jar"
        )
    });
    let mut start = [0; 2];
    coded
        || std::fs::File::open(path).is_ok_and(|mut f| f.read_exact(&mut start).is_ok())
            && &start == b"#!"
}

/// The program or script that `command` runs: the first file that is the command's own word, that
/// follows an interpreter, or that is a script wherever it stands (`timeout 5 ./t.py`, `uv run
/// t.py`, `python3 -W ignore t.py`). Not the data files a command names.
fn program<'a>(command: &'a str, dir: Option<&Path>) -> Option<&'a str> {
    let mut first = true;
    let mut interpreted = false;
    for word in words(command).skip_while(|w| name(w) == "env" || w.contains('=')) {
        if is_interpreter(word) {
            (first, interpreted) = (false, true);
        } else if matches!(word, "-m" | "-c" | "-e") {
            // What follows is no file.
            (first, interpreted) = (false, false);
        } else if !word.starts_with('-') {
            let word = word.strip_prefix("./").unwrap_or(word);
            let path = at(dir, Path::new(word));
            if path.is_file() && (first || interpreted || is_script(&path)) {
                return Some(word);
            }
            first = false;
        }
    }
    None
}

/// The program or script of the command, when an output under comparison names it, after the rules
/// of the contract. Not the other files a command names: a data file is not the original.
pub(super) fn of(command: &str, run: &RunOutput, opts: &DiffOptions) -> Option<String> {
    let word = program(command, opts.dir.as_deref())?;
    if !word.contains(['/', '.']) {
        return None;
    }
    let shown = compared(run, opts);
    let holds = |word: &str| {
        shown
            .iter()
            .any(|line| line.windows(word.len()).any(|w| w == word.as_bytes()))
    };
    holds(word).then(|| word.to_string())
}

/// A file that a warning of an interpreter names, in an output under comparison: `…/x.py:7:
/// FutureWarning: …`. The path is where this machine has the original, which no port can print.
/// The input and the fixture of the case are not the original: a line about them is what the
/// program is for.
pub(super) fn warned(run: &RunOutput, case: &CaseSpec, opts: &DiffOptions) -> Option<String> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(r"(?m)^(\S*/\S+\.(?:py|pyc|js|mjs|cjs|rb|php)):\d+: \w+Warning\b").ok()
    });
    let re = re.as_ref()?;
    compared(run, opts).iter().find_map(|line| {
        let line = String::from_utf8_lossy(line);
        let path = re.captures(&line)?.get(1)?.as_str();
        let file = at(opts.dir.as_deref(), Path::new(path));
        (file.is_file() && !of_the_case(Path::new(path), case, opts)).then(|| path.to_string())
    })
}

/// Whether `path`, as printed, is the input of the case or a file of its fixture.
fn of_the_case(path: &Path, case: &CaseSpec, opts: &DiffOptions) -> bool {
    let dir = opts.dir.as_deref();
    let real = |p: &Path| std::fs::canonicalize(at(dir, p)).ok();
    let printed = real(path);
    let input = case.input.as_deref().and_then(real);
    let fixture = fixture_of(case, opts);
    input.is_some() && input == printed
        || fixture.is_some_and(|fixture| {
            // Printed from the copy that the run had, or by where the fixture is.
            (path.is_relative() && at(dir, fixture).join(path).is_file())
                || real(fixture).is_some_and(|f| printed.is_some_and(|p| p.starts_with(f)))
        })
}

/// The lines under comparison, after the rules of the contract.
fn compared(run: &RunOutput, opts: &DiffOptions) -> Vec<Vec<u8>> {
    let mut streams = vec![("stdout", &run.stdout)];
    if opts.compare_stderr {
        streams.push(("stderr", &run.stderr));
    }
    streams
        .into_iter()
        .flat_map(|(stream, bytes)| prepare(bytes, stream, Side::Old, opts))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::program;

    #[test]
    fn finds_the_script_behind_what_comes_before_it() {
        let dir = std::env::temp_dir().join(format!("riir-program-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        for file in ["u.py", "tool", "conf.ini", "data.txt"] {
            std::fs::write(dir.join(file), "x\n").unwrap();
        }
        for (command, script) in [
            ("python3 -W ignore u.py {}", Some("u.py")),
            ("python3 -X utf8 u.py {}", Some("u.py")),
            ("timeout 5 python3 u.py {}", Some("u.py")),
            ("env -i /usr/bin/python3 u.py {}", Some("u.py")),
            ("uv run u.py {}", Some("u.py")),
            ("docker run --rm -v .:/w img python u.py {}", Some("u.py")),
            ("A=1 ./tool --config conf.ini {}", Some("tool")),
            ("perl tool conf.ini", Some("tool")),
            ("python3 -m mod data.txt", None),
        ] {
            assert_eq!(program(command, Some(&dir)), script, "{command}");
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
