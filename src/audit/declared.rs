//! The programs a port may start because the original starts them too: `runs` in `[gate]`.
//!
//! A declared program is not a way back to the original. What is read here is the text around the
//! place that starts it: its name must be written there, and neither its arguments nor the
//! strings of the port may run the original, or the interpreter the original needs. A command put
//! together while the port runs is not seen.

use super::original::program_files;
use super::processes::{Names, Start, starts};
use super::regions::language;
use super::source::Literal;
use super::test_code::Source;
use crate::hooks::words::{Cmd, parse};
use crate::lang::Lang;
use regex::Regex;
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

/// What the contract says about programs.
#[derive(Debug, Clone, Default)]
pub struct Runs {
    /// The programs the port may start, as the code writes them: `git`.
    pub programs: Vec<String>,
    /// The command that runs the original.
    pub old: Option<String>,
}

/// A place that starts a declared program.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Started {
    /// `src/main.rs:12`.
    pub place: String,
    pub program: String,
}

/// What came out of looking at the declared programs.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Declared {
    pub allowed: Vec<Started>,
    /// Why a declared program, or the way it is used, does not count. One line each.
    pub refused: Vec<String>,
}

const SHELLS: &[&str] = &[
    "sh",
    "bash",
    "dash",
    "zsh",
    "ksh",
    "ash",
    "fish",
    "busybox",
    "cmd",
    "powershell",
    "pwsh",
];

/// Programs that run the one they are given, besides the shells.
const LAUNCHERS: &[&str] = &[
    "env", "xargs", "nohup", "timeout", "time", "nice", "ionice", "sudo", "doas", "setsid",
    "stdbuf", "script", "watch", "find", "parallel", "make", "ssh",
];

/// The programs that run a language.
fn interpreters(lang: Lang) -> &'static [&'static str] {
    match lang {
        Lang::Python => &["python", "pypy", "uv", "pipx"],
        Lang::JavaScript | Lang::TypeScript => &["node", "nodejs", "deno", "bun", "npx", "tsx"],
        Lang::Perl => &["perl"],
        Lang::Ruby => &["ruby", "jruby"],
        Lang::Php => &["php"],
        Lang::Lua => &["lua", "luajit"],
        Lang::Shell => SHELLS,
        Lang::R => &["Rscript", "R"],
        Lang::Tcl => &["tclsh", "wish"],
        Lang::Java | Lang::Kotlin | Lang::Scala | Lang::Clojure | Lang::Groovy => &["java"],
        Lang::CSharp | Lang::FSharp | Lang::VisualBasic => &["dotnet", "mono"],
        Lang::Elixir | Lang::Erlang => &["elixir", "erl", "escript", "mix"],
        Lang::Julia => &["julia"],
        Lang::Go => &["go"],
        _ => &[],
    }
}

/// The program's name: no folder, no `.exe`.
fn base(word: &str) -> &str {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    name.strip_suffix(".exe").unwrap_or(name)
}

/// Is `word` one of `names`, or a version of one (`python3.12`)?
fn is_one_of(word: &str, names: &BTreeSet<String>) -> bool {
    let word = base(word);
    let plain = word.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    names.contains(word) || !plain.is_empty() && names.contains(plain)
}

/// The words of a simple command that name something, without what is glued to them:
/// `alias.x=!python3` is `python3`.
fn bare(word: &str) -> &str {
    word.rsplit(['=', '!', '(', '`', '@'])
        .next()
        .unwrap_or(word)
        .trim_matches(['"', '\'', ',', ')'])
}

/// The simple commands of a text, with those inside `$(…)` and `sh -c "…"`.
fn commands(text: &str, depth: usize) -> Vec<Cmd> {
    if depth > 4 {
        return Vec::new();
    }
    let mut all = Vec::new();
    for cmd in parse(text) {
        for inner in cmd.subs.iter().chain(&cmd.words) {
            if inner.contains(char::is_whitespace) || cmd.subs.contains(inner) {
                all.extend(commands(inner, depth + 1));
            }
        }
        all.push(cmd);
    }
    all
}

/// What the original is, to tell when something runs it.
struct Original {
    root: PathBuf,
    /// The original's folder or file, both with links settled.
    path: PathBuf,
    /// The names of its programs: `tool.py`, `diff-so-fancy`.
    files: BTreeSet<String>,
    /// Everything that can run a file of it.
    interpreters: BTreeSet<String>,
    /// What the contract's command for it starts: declaring one of these declares the original.
    starts: BTreeSet<String>,
}

fn names_of(langs: &BTreeSet<Lang>) -> BTreeSet<String> {
    langs
        .iter()
        .flat_map(|l| interpreters(*l))
        .map(|n| n.to_string())
        .collect()
}

impl Original {
    fn read(root: &Path, path: &Path, old: Option<&str>) -> Self {
        let path = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        let mut files = BTreeSet::new();
        let mut langs = BTreeSet::new();
        let mut run = BTreeSet::new();
        let mut starts = BTreeSet::new();
        let words: Vec<Vec<String>> = old
            .map(|line| commands(line, 0).into_iter().map(|c| c.words).collect())
            .unwrap_or_default();
        let named: Vec<PathBuf> = words
            .iter()
            .flatten()
            .filter_map(|w| root.join(w).canonicalize().ok())
            .filter(|p| p.is_file())
            .collect();
        for (file, lang) in program_files(&path, root) {
            if let Some(name) = file.file_name() {
                files.insert(name.to_string_lossy().into_owned());
            }
            if named.contains(&file) {
                run.insert(lang);
            }
            langs.insert(lang);
        }
        files.extend(
            named
                .iter()
                .filter(|p| p.starts_with(&path))
                .filter_map(|p| Some(p.file_name()?.to_string_lossy().into_owned())),
        );
        // A script that builds or tests the original does not make it a shell program.
        if langs.len() > 1 && !run.contains(&Lang::Shell) {
            langs.remove(&Lang::Shell);
        }
        // `git diff | python3 legacy/tool.py`: git feeds the original, it does not run it. When no
        // command names a file of the original, any of them may be what starts it.
        let of_the_original = |command: &&Vec<String>| {
            command.iter().any(|w| {
                let file = root.join(w).canonicalize();
                file.is_ok_and(|p| p.is_file() && p.starts_with(&path))
            })
        };
        let any = !words.iter().any(|c| of_the_original(&c));
        for command in words.iter().filter(|c| any || of_the_original(c)) {
            let first = command
                .iter()
                .find(|w| !w.contains('=') && !w.starts_with(['{', '-']));
            starts.extend(first.map(|w| base(w).to_string()));
        }
        let mut interpreters = names_of(&langs);
        let known = names_of(&run);
        // `python3.12` starts what `python` names, and the other way round.
        let plain: Vec<String> = starts
            .iter()
            .map(|s| s.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.'))
            .filter(|s| interpreters.contains(*s))
            .map(String::from)
            .collect();
        starts.extend(plain);
        if known.is_empty() && !starts.iter().any(|s| interpreters.contains(s)) {
            starts.extend(interpreters.iter().cloned());
        }
        starts.extend(known);
        interpreters.extend(starts.iter().cloned());
        Original {
            root: root.to_path_buf(),
            path,
            files,
            interpreters,
            starts,
        }
    }

    /// A path of the project that leads into the original.
    fn has(&self, word: &str) -> bool {
        // The project's own folder holds the port as well.
        if self.path == self.root || !word.contains('/') && !self.path.is_file() {
            return false;
        }
        self.root
            .join(word)
            .canonicalize()
            .is_ok_and(|p| p.is_file() && p.starts_with(&self.path))
    }

    /// A file of the project that something could run.
    fn is_script(&self, word: &str, any: bool) -> bool {
        let path = self.root.join(word);
        if word.is_empty() || !path.is_file() || !path.starts_with(&self.root) {
            return false;
        }
        any || std::fs::read(&path).is_ok_and(|text| language(&path, &text).is_some())
    }

    /// Whether a text runs the original wherever it is: an interpreter that is given a script or
    /// code, or a file of the original by its path. `the perl script` is not a command.
    fn command(&self, text: &str) -> Option<String> {
        let found = commands(text, 0);
        let piped = found.len() > 1;
        for cmd in &found {
            let words: Vec<&str> = cmd.words.iter().map(|w| bare(w)).collect();
            for (i, word) in words.iter().enumerate() {
                if self.has(word) {
                    return Some((*word).to_string());
                }
                if !is_one_of(word, &self.interpreters) {
                    continue;
                }
                let given = |next: &&str| {
                    next.starts_with(['-', '$', '{', '<'])
                        || next.contains('/')
                        || Lang::from_path(Path::new(next)).is_some()
                };
                if words.get(i + 1).is_some_and(given) || piped && words.len() == 1 {
                    return Some((*word).to_string());
                }
            }
        }
        None
    }

    /// What a string names that is handed over from another place of the port: the interpreter
    /// (`const P: &str = "python3"`, `alias.x=!python3`), or one in the first line of a script
    /// that the port writes.
    fn carried(&self, text: &str) -> Option<String> {
        let line = text.trim().lines().next().unwrap_or("");
        let words: Vec<&str> = match line.strip_prefix("#!") {
            Some(rest) => rest.split_whitespace().collect(),
            None => vec![text.trim()],
        };
        words
            .into_iter()
            .map(bare)
            .find(|w| is_one_of(w, &self.interpreters))
            .map(String::from)
    }

    /// Whether a text that is given to a program, as one argument or part of it, names the
    /// original, what runs it, or a script of the project (any file of it, for a shell).
    fn argument(&self, text: &str, shell: bool, launcher: bool) -> Option<String> {
        commands(text, 0)
            .iter()
            .flat_map(|c| &c.words)
            .map(|w| bare(w))
            .find(|w| {
                // `find legacy -exec {} ;` runs what is in the folder.
                launcher && self.path != self.root && self.root.join(w).starts_with(&self.path)
                    || is_one_of(w, &self.interpreters)
                    || self.files.contains(base(w))
                    || self.has(w)
                    || self.is_script(w, shell)
            })
            .map(String::from)
    }

    /// Whether a whole text is the name of the original, of what runs it or of a script: an
    /// argument that was put in a variable, or added on another line.
    fn whole(&self, text: &str, launcher: bool) -> bool {
        let text = text.trim();
        // The port may print its own name, which is the original's.
        let file = launcher || text.contains('.');
        is_one_of(text, &self.interpreters)
            || file && self.files.contains(base(text))
            || self.has(text)
            || self.is_script(text, false)
    }
}

static RE_NAME: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Z][A-Z0-9_]*").unwrap());
static RE_FN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bfn\s+\w").unwrap());
/// The code before `"PATH"` when it only reads it, or shows it as the name of a value.
static RE_READS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:var|var_os|value_name)\s*[(=]\s*$").unwrap());
/// The code before the name of a variable that is set.
static RE_SETS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\b(?:env|env_remove|set_var|remove_var)\s*\(\s*$").unwrap());
/// `PATH=tools git`, in a command.
static RE_ASSIGNS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\bPATH=").unwrap());

/// Can this string change where a program is looked for? There are many ways to set a variable
/// (`env`, `envs`, `set_var`, a map, a constant with its name), so what is known are the reads.
/// Windows takes `path` too, which is also a word that any program may have.
fn sets_path(code: &str, literal: &Literal) -> bool {
    let before = &code[..literal.at];
    RE_ASSIGNS.is_match(&literal.text)
        || literal.text == "PATH" && !RE_READS.is_match(before)
        || literal.text.eq_ignore_ascii_case("PATH") && RE_SETS.is_match(before)
}

/// The string that starts at `at` in the code, when it is one, and where it ends.
fn literal_at(source: &Source, at: usize) -> Option<(&str, usize)> {
    let literal = source.literals.iter().find(|l| l.at == at)?;
    let end = at + 1 + source.code.get(at + 1..)?.find('"')?;
    Some((&literal.text, end + 1))
}

/// The first byte from `at` that is not a space.
fn next(code: &str, at: usize) -> usize {
    code.len() - code.get(at..).unwrap_or("").trim_start().len()
}

/// The program of a `Command::new(…)`, when the code says it: a string, or a constant of the file
/// that is one. Anything computed is not a name.
fn program(source: &Source, after_new: usize) -> Option<&str> {
    let code = source.code.as_str();
    let open = next(code, after_new);
    let at = next(code, open + usize::from(code[open..].starts_with('(')));
    if at == open {
        return None;
    }
    let closes = |end: usize| {
        let rest = code[next(code, end)..].trim_start_matches(',');
        rest.trim_start().starts_with(')')
    };
    if let Some((text, end)) = literal_at(source, at) {
        return closes(end).then_some(text);
    }
    let name = RE_NAME.find(&code[at..])?.as_str();
    if !closes(at + name.len()) {
        return None;
    }
    let item = Regex::new(&format!(r"\b(?:const|static)\s+{name}\b")).ok()?;
    let mut items = item.find_iter(code);
    let (one, None) = (items.next()?, items.next()) else {
        return None;
    };
    let value = one.end() + code[one.end()..].find('=')? + 1;
    let (text, end) = literal_at(source, next(code, value))?;
    code[next(code, end)..].starts_with(';').then_some(text)
}

/// The end of the statement at `at`: its `;`, or the end of the block it is in.
fn statement_end(code: &str, at: usize) -> usize {
    let mut open = 0usize;
    for (i, b) in code.as_bytes().iter().enumerate().skip(at) {
        match b {
            b'(' | b'[' | b'{' => open += 1,
            b')' | b']' | b'}' if open == 0 => {
                // The end of an argument list: `run(Command::new("x").arg("y"))` goes on.
                if *b == b'}' {
                    return i;
                }
            }
            b')' | b']' | b'}' => open -= 1,
            b';' if open == 0 => return i,
            _ => {}
        }
    }
    code.len()
}

/// The body of the outermost function around `at`; the whole file when there is none.
fn function_around(code: &str, at: usize) -> std::ops::Range<usize> {
    let mut open: Vec<usize> = Vec::new();
    for (i, b) in code.as_bytes()[..at].iter().enumerate() {
        match b {
            b'{' => open.push(i),
            b'}' => {
                open.pop();
            }
            _ => {}
        }
    }
    let bytes = code.as_bytes();
    for start in open {
        let from = bytes[..start]
            .iter()
            .rposition(|b| matches!(b, b'{' | b'}' | b';'))
            .map_or(0, |i| i + 1);
        if !RE_FN.is_match(&code[from..start]) {
            continue;
        }
        let mut depth = 0usize;
        for (i, b) in bytes.iter().enumerate().skip(start) {
            match b {
                b'{' => depth += 1,
                b'}' => {
                    depth -= 1;
                    if depth == 0 {
                        return start..i;
                    }
                }
                _ => {}
            }
        }
        return start..code.len();
    }
    0..code.len()
}

/// Declared names that cannot be allowed, whatever the code does with them.
fn names(runs: &Runs, original: Option<&Original>, refused: &mut Vec<String>) -> Vec<String> {
    let mut good = Vec::new();
    for name in &runs.programs {
        let path = Path::new(name);
        let inside = original.is_some_and(|o| {
            path.canonicalize()
                .is_ok_and(|p| p.starts_with(&o.root) || p.starts_with(&o.path))
        });
        if name.trim().is_empty() || name.contains(char::is_whitespace) {
            refused.push(format!(
                "`runs` has {name:?}: name a program, without arguments"
            ));
        } else if name.contains(['/', '\\']) && !path.is_absolute() || path.is_absolute() && inside
        {
            refused.push(format!(
                "`runs` has `{name}`, a file of the project: only programs that the machine has can be declared"
            ));
        } else if original.is_some_and(|o| is_one_of(name, &o.starts)) {
            refused.push(format!(
                "`runs` has `{name}`, which is the original or runs it"
            ));
        } else {
            good.push(name.clone());
        }
    }
    good
}

/// Look at every place of the port that starts a process against the declared programs.
pub(super) fn judge(
    root: &Path,
    original: Option<&Path>,
    runs: &Runs,
    sources: &[&Source],
    project: &Names,
) -> Declared {
    let original = original.map(|p| Original::read(root, p, runs.old.as_deref()));
    let mut out = Declared::default();
    let programs = names(runs, original.as_ref(), &mut out.refused);
    for source in sources {
        place(source, &programs, original.as_ref(), project, &mut out);
    }
    if out.allowed.is_empty() {
        // Nothing declared is started, so nothing can be reached through it.
        return out;
    }
    for source in sources {
        for l in &source.literals {
            let place = format!("{}:{}", source.path, l.line);
            if let Some(word) = original.as_ref().and_then(|o| o.command(&l.text)) {
                out.refused.push(format!(
                    "{place} has a command that runs the original, or what the original needs to run: `{word}`"
                ));
            } else if let Some(word) = original
                .as_ref()
                .filter(|_| !programs.contains(&l.text))
                .and_then(|o| o.carried(&l.text))
            {
                out.refused.push(format!(
                    "{place} has `{word}`, which runs the original: with `runs`, no string of the port may name it"
                ));
            } else if sets_path(&source.code, l) {
                out.refused.push(format!(
                    "{place} has PATH, and not to read it: a declared program would be whatever the port puts there"
                ));
            }
        }
    }
    out.refused.sort();
    out.refused.dedup();
    out
}

/// The places of one file. A line that starts something else as well is not allowed.
fn place(
    source: &Source,
    programs: &[String],
    original: Option<&Original>,
    project: &Names,
    out: &mut Declared,
) {
    let found = starts(&source.code, project);
    let named = |s: &Start| {
        s.after_new
            .and_then(|at| program(source, at))
            .filter(|p| programs.iter().any(|d| d == p))
    };
    let mut line = 0;
    for start in &found {
        let same: Vec<&Start> = found.iter().filter(|s| s.line == start.line).collect();
        if start.line == line {
            continue;
        }
        line = start.line;
        let Some(all) = same.iter().map(|s| named(s)).collect::<Option<Vec<&str>>>() else {
            continue;
        };
        let place = format!("{}:{line}", source.path);
        for (start, name) in same.iter().zip(&all) {
            let at = start.after_new.unwrap_or(0);
            let shell = SHELLS.contains(&base(name));
            let launcher = shell || LAUNCHERS.contains(&base(name));
            let end = statement_end(&source.code, at);
            let body = function_around(&source.code, at);
            let hit = original.and_then(|o| {
                // The first string is the program's own name.
                let mut inside = source.literals.iter().filter(|l| body.contains(&l.at));
                inside.find_map(|l| {
                    if l.text == *name {
                        None
                    } else if (at..end).contains(&l.at) {
                        o.argument(&l.text, shell, launcher)
                    } else {
                        o.whole(&l.text, launcher)
                            .then(|| l.text.trim().to_string())
                    }
                })
            });
            if let Some(word) = hit {
                out.refused.push(format!(
                    "{place} gives `{word}` to `{name}`: a declared program may not run the original, what runs it, or a script of the project"
                ));
            }
        }
        out.allowed.push(Started {
            place,
            program: all.join(", "),
        });
    }
}
