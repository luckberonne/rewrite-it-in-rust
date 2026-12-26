//! `cargo riir coverage`: which parts of the original no case runs.
//!
//! The cases are the contract: what they never run can be left out of the port, or be wrong in it,
//! and every check passes. This runs the original on them, notes which lines run, and lists the
//! functions and lines that none does. Python and Node.js can be watched without installing a thing;
//! for the rest there is `lcov.info`, which most coverage tools write.
//!
//! A line that runs is not a line that is checked: a case can run it and print nothing of what it
//! did. So this finds what is missing, and its number is no score.

mod lcov;
mod show;
mod v8;

pub use show::text;

use crate::diff::{self, DiffOptions};
use crate::scan::is_called_a_driver;
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

/// The module that Python imports by itself before a program.
const HOOK: &str = include_str!("sitecustomize.py");
/// What says which lines of a file can run, apart from the program.
const DESCRIBE: &str = include_str!("describe.py");
/// The name of a function that has none.
const NAMELESS: &str = "(a function without a name)";
/// A program that is watched is slower.
const SLOWER: u32 = 10;
/// The extensions of the sources of each language that can be watched.
const PYTHON: &[&str] = &["py"];
const JAVASCRIPT: &[&str] = &["js", "mjs", "cjs", "jsx", "ts", "mts", "cts", "tsx"];
/// Folders with no code of the program itself.
const NOT_ITS_OWN: [&str; 9] = [
    "node_modules",
    "site-packages",
    "dist-packages",
    ".venv",
    "venv",
    ".git",
    ".riir",
    "target",
    "__pycache__",
];
/// Files of an original that no user of it runs.
const ASIDE: [&str; 9] = [
    "test",
    "tests",
    "testing",
    "__tests__",
    "docs",
    "examples",
    "benchmarks",
    "setup.py",
    "conftest.py",
];

/// What is known of a file while it is put together.
#[derive(Debug, Default)]
struct FileCover {
    loaded: bool,
    /// The lines that can run.
    lines: BTreeSet<u32>,
    ran: BTreeSet<u32>,
    /// The first line of the statement that a line is in, when it is another.
    first: BTreeMap<u32, u32>,
    /// By line, name and place in the line.
    functions: BTreeMap<(u32, String, usize), Function>,
    problem: Option<String>,
}

#[derive(Debug)]
struct Function {
    lines: Vec<u32>,
    ran: bool,
}

#[derive(Debug, Serialize)]
pub struct Report {
    /// The program, or the file that was read instead.
    pub from: String,
    pub cases: usize,
    pub generated: usize,
    pub seed: Option<u64>,
    /// Lines that can run, and those that did.
    pub lines: usize,
    pub lines_run: usize,
    pub functions: usize,
    pub functions_run: usize,
    pub files: Vec<File>,
    /// Files that ran and could not be measured. The lines above are not of them.
    pub not_measured: usize,
    /// Functions that no case calls, the longest first.
    pub not_called: Vec<NotCalled>,
    /// Lines that no case runs, in functions that one does, the longest stretch first.
    pub not_run: Vec<Stretch>,
    pub notes: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct File {
    pub path: String,
    pub lines: usize,
    pub lines_run: usize,
    /// No case even loads it.
    pub loaded: bool,
}

#[derive(Debug, Serialize)]
pub struct NotCalled {
    pub path: String,
    pub line: u32,
    pub name: String,
    pub lines: usize,
}

#[derive(Debug, Serialize)]
pub struct Stretch {
    pub path: String,
    pub first: u32,
    pub last: u32,
    pub lines: usize,
    /// The first of them.
    pub text: String,
}

impl Report {
    /// From 0 to 100.
    pub fn percent(&self) -> f64 {
        if self.lines == 0 {
            return 0.0;
        }
        100.0 * self.lines_run as f64 / self.lines as f64
    }
}

/// Where the project and its original are.
struct Place {
    /// The project's folder, by its real path.
    dir: PathBuf,
    /// The original, when somebody said which it is.
    originals: Vec<PathBuf>,
}

impl Place {
    fn new(opts: &DiffOptions, original: &[PathBuf]) -> Result<Self> {
        let dir = opts.dir.clone().unwrap_or_default();
        let dir = std::path::absolute(&dir).unwrap_or(dir);
        let dir = dir.canonicalize().unwrap_or(dir);
        let originals = original
            .iter()
            .map(|o| {
                let full = dir.join(o);
                full.canonicalize()
                    .with_context(|| format!("there is no original at {}", full.display()))
            })
            .collect::<Result<_>>()?;
        Ok(Self { dir, originals })
    }

    fn roots(&self) -> &[PathBuf] {
        if self.originals.is_empty() {
            std::slice::from_ref(&self.dir)
        } else {
            &self.originals
        }
    }

    /// Does the file count? Without a word on which the original is, all that ran in the project,
    /// but not what drives the cases or was installed.
    fn wants(&self, path: &Path) -> bool {
        let Some(rest) = self.roots().iter().find_map(|r| path.strip_prefix(r).ok()) else {
            return false;
        };
        let installed = rest
            .components()
            .any(|c| NOT_ITS_OWN.iter().any(|n| c.as_os_str() == *n));
        !installed && (!self.originals.is_empty() || !is_called_a_driver(&rest.to_string_lossy()))
    }

    fn shown(&self, path: &Path) -> String {
        let shown = path.strip_prefix(&self.dir).unwrap_or(path);
        if shown.as_os_str().is_empty() {
            return "the folder of riir.toml".to_string();
        }
        shown.to_string_lossy().replace('\\', "/")
    }

    /// The sources of the original with these extensions, loaded by a case or not.
    fn sources(&self, extensions: &[&str]) -> Vec<PathBuf> {
        let mut found = Vec::new();
        let mut left = self.originals.clone();
        while let Some(path) = left.pop() {
            if path.is_dir() {
                let entries = std::fs::read_dir(&path).into_iter().flatten().flatten();
                // A link can lead out, or around.
                let own = entries.filter(|e| e.file_type().is_ok_and(|t| !t.is_symlink()));
                left.extend(own.map(|e| e.path()));
                continue;
            }
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            let is_one = path
                .extension()
                .is_some_and(|e| extensions.iter().any(|x| e == *x));
            let rest = self
                .originals
                .iter()
                .find_map(|o| path.strip_prefix(o).ok())
                .unwrap_or(&path);
            let aside = rest
                .components()
                .any(|c| ASIDE.iter().any(|n| c.as_os_str() == *n));
            let test =
                name.starts_with("test_") || name.contains(".test.") || name.contains(".spec.");
            if is_one && !aside && !test && !name.ends_with(".d.ts") && self.wants(&path) {
                found.push(path);
            }
        }
        found.sort();
        found
    }
}

/// What the Python side says of a file.
#[derive(Deserialize)]
struct About {
    path: String,
    lines: BTreeSet<u32>,
    /// The first line of the statement that a line is in, when it is another.
    #[serde(default)]
    first: BTreeMap<u32, u32>,
    functions: Vec<AboutFunction>,
    problem: Option<String>,
}

#[derive(Deserialize)]
struct AboutFunction {
    line: u32,
    name: String,
    lines: Vec<u32>,
}

/// Runs the original on the cases of the contract, and says what none of them runs.
pub fn run(opts: &DiffOptions, original: &[PathBuf]) -> Result<Report> {
    let place = Place::new(opts, original)?;
    let scratch = diff::fresh_temp_dir()?;
    let notes = scratch.0.canonicalize().unwrap_or(scratch.0.clone());
    let (hook, python, node) = (notes.join("hook"), notes.join("python"), notes.join("node"));
    for dir in [&hook, &python, &node] {
        std::fs::create_dir(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let write = |to: PathBuf, text: String| {
        std::fs::write(&to, text).with_context(|| format!("cannot write {}", to.display()))
    };
    let list = |all: &[PathBuf]| {
        let all: Vec<_> = all.iter().map(|p| p.to_string_lossy()).collect();
        all.join("\n")
    };
    write(hook.join("sitecustomize.py"), HOOK.to_string())?;
    write(python.join("roots"), list(place.roots()))?;

    let watched = watched(opts, &hook, &python, &node);
    let mut silent = Vec::new();
    let mut before = weight(&[&python, &node]);
    let ran = diff::run_original(&watched, &mut |case| {
        let now = weight(&[&python, &node]);
        if now == before {
            silent.push(case.name.clone());
        }
        before = now;
    })?;

    let mut files = BTreeMap::new();
    let mut more = Vec::new();
    let python_ran = read_python(&python, &place, &opts.env, &mut files, &mut more)?;
    let node_ran = read_node(&node, &place, &mut files)?;
    if !python_ran && !node_ran {
        bail!(nothing(&place, &ran.broken));
    }
    if node_ran {
        for path in place.sources(JAVASCRIPT) {
            let lines = v8::lines(&path).unwrap_or_default();
            let file = files.entry(path).or_default();
            if !file.loaded {
                file.lines = lines;
            }
        }
    }
    let mut report = put_together(&files, &place);
    if report.lines == 0 {
        bail!(
            "the original ran, and none of its lines could be measured: {}",
            report.notes.join("; ")
        );
    }
    report.notes.extend(more);
    report.from.clone_from(&opts.old);
    report.cases = ran.cases;
    report.generated = ran.generated;
    report.seed = ran.seed;
    report.notes.extend(about_the_run(
        &ran.broken,
        &silent,
        ran.cases + ran.generated,
    ));
    if place.originals.is_empty() {
        report.notes.push(
            "nothing says where the original is, so a file that no case loads is not here: `original` in [gate], or --original PATH".to_string(),
        );
    }
    Ok(report)
}

/// The same from a file that another tool wrote. Nothing runs.
pub fn read_lcov(file: &Path, opts: &DiffOptions, original: &[PathBuf]) -> Result<Report> {
    let bytes = std::fs::read(file).with_context(|| format!("cannot read {}", file.display()))?;
    let place = Place::new(opts, original)?;
    let mut files = lcov::read(&String::from_utf8_lossy(&bytes), &place.dir)
        .with_context(|| format!("cannot use {}", file.display()))?;
    if !place.originals.is_empty() {
        let all = files.len();
        files.retain(|path, _| place.wants(path));
        if files.is_empty() {
            bail!(
                "none of the {all} file(s) in {} is in the original ({}): the paths in it are read from the folder of riir.toml",
                file.display(),
                place
                    .originals
                    .iter()
                    .map(|o| place.shown(o))
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
    let mut report = put_together(&files, &place);
    report.from = file.display().to_string();
    report.notes.push(
        "this file says what ran when it was made: make it with the cases of riir.toml and nothing else".to_string(),
    );
    Ok(report)
}

/// The contract, with what makes the programs tell.
fn watched(opts: &DiffOptions, hook: &Path, python: &Path, node: &Path) -> DiffOptions {
    let mut opts = DiffOptions {
        old_recorded: None,
        known: diff::Known::default(),
        jobs: 1,
        timeout: opts.timeout.saturating_mul(SLOWER),
        timeout_factor: None,
        ..opts.clone()
    };
    let separator = if cfg!(windows) { ';' } else { ':' };
    let hook = hook.to_string_lossy().into_owned();
    // Before the folders that the program has already, wherever they are said.
    let add = |env: &mut Vec<(String, String)>| {
        let mut had = false;
        for (_, value) in env.iter_mut().filter(|(name, _)| name == "PYTHONPATH") {
            *value = format!("{hook}{separator}{value}");
            had = true;
        }
        had
    };
    if !add(&mut opts.env) {
        let inherited = std::env::var("PYTHONPATH").ok();
        let value = match inherited.filter(|v| !opts.clean_env && !v.is_empty()) {
            Some(value) => format!("{hook}{separator}{value}"),
            None => hook.clone(),
        };
        opts.env.push(("PYTHONPATH".to_string(), value));
    }
    for case in &mut opts.cases {
        add(&mut case.env);
    }
    let own = |name: &str, path: &Path| (name.to_string(), path.to_string_lossy().into_owned());
    opts.env.push(own("RIIR_COVER", python));
    opts.env.push(own("NODE_V8_COVERAGE", node));
    opts
}

/// How much is written there: it grows with each program that tells something.
fn weight(dirs: &[&PathBuf]) -> u64 {
    dirs.iter()
        .filter_map(|d| std::fs::read_dir(d).ok())
        .flat_map(|entries| entries.flatten())
        .filter_map(|e| e.metadata().ok())
        .map(|m| m.len() + 1)
        .sum()
}

fn entries(dir: &Path, start: &str) -> Vec<PathBuf> {
    let all = std::fs::read_dir(dir).into_iter().flatten().flatten();
    let mut found: Vec<PathBuf> = all
        .filter(|e| e.file_name().to_string_lossy().starts_with(start))
        .map(|e| e.path())
        .collect();
    found.sort();
    found
}

/// Whether a line of the original ran under Python.
fn read_python(
    dir: &Path,
    place: &Place,
    env: &[(String, String)],
    files: &mut BTreeMap<PathBuf, FileCover>,
    notes: &mut Vec<String>,
) -> Result<bool> {
    let mut ran: Vec<(bool, u32, PathBuf)> = Vec::new();
    // The files that each interpreter ran: what a line has depends on its version.
    let mut by: BTreeMap<String, BTreeSet<PathBuf>> = BTreeMap::new();
    let mut seen = BTreeSet::new();
    let mut left = 0;
    for path in entries(dir, "py-") {
        let bytes = std::fs::read(&path)?;
        let mut python = String::new();
        for line in String::from_utf8_lossy(&bytes).lines() {
            let mut parts = line.splitn(3, '\t');
            let (Some(what), Some(number), Some(rest)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            match what {
                "E" => python = rest.to_string(),
                "T" => left += 1,
                _ => {
                    let path = PathBuf::from(rest);
                    if !place.wants(&path) {
                        continue;
                    }
                    let Ok(number) = number.parse::<u32>() else {
                        continue;
                    };
                    if seen.insert(path.clone()) {
                        by.entry(python.clone()).or_default().insert(path.clone());
                    }
                    ran.push((what == "F", number, path));
                }
            }
        }
    }
    if left > 0 {
        notes.push(format!(
            "{left} process(es) took away what watches the lines (`sys.settrace`), so more may have run than what is here: Python 3.12 or later does not have this problem"
        ));
    }
    let Some(first) = by.values_mut().next() else {
        return Ok(false);
    };
    first.extend(
        place
            .sources(PYTHON)
            .into_iter()
            .filter(|p| !seen.contains(p)),
    );
    for (python, paths) in &by {
        describe(python, paths, dir, env, files)?;
    }
    for (function, number, path) in ran {
        let file = files.entry(path).or_default();
        file.loaded = true;
        if function {
            let same = file
                .functions
                .iter_mut()
                .filter(|((l, _, _), _)| *l == number);
            same.for_each(|(_, f)| f.ran = true);
        } else {
            let number = file.first.get(&number).copied().unwrap_or(number);
            if file.lines.contains(&number) {
                file.ran.insert(number);
            }
        }
    }
    Ok(true)
}

/// Asks an interpreter which lines of these files can run.
fn describe(
    python: &str,
    paths: &BTreeSet<PathBuf>,
    dir: &Path,
    env: &[(String, String)],
    files: &mut BTreeMap<PathBuf, FileCover>,
) -> Result<()> {
    let (script, list) = (dir.join("describe.py"), dir.join("list"));
    std::fs::write(&script, DESCRIBE)?;
    let all: Vec<_> = paths.iter().map(|p| p.to_string_lossy()).collect();
    std::fs::write(&list, all.join("\n"))?;
    // Neither the folder of the program nor its variables: it could have an `ast.py` of its own.
    let out = std::process::Command::new(python)
        .args(["-I", "-S", "-B"])
        .args([&script, &list])
        .current_dir(dir)
        .envs(env.iter().map(|(k, v)| (k, v)))
        .stdin(std::process::Stdio::null())
        .output();
    let (text, problem) = match out {
        Ok(out) => {
            let said = String::from_utf8_lossy(&out.stderr);
            let last = said.lines().last().unwrap_or_default().to_string();
            (out.stdout, format!("{python} did not read it: {last}"))
        }
        Err(e) => (Vec::new(), format!("cannot run {python:?} to read it: {e}")),
    };
    for path in paths {
        files.entry(path.clone()).or_default().problem = Some(problem.clone());
    }
    for line in text.split(|b| *b == b'\n') {
        let Ok(about) = serde_json::from_slice::<About>(line) else {
            continue;
        };
        let file = files.entry(PathBuf::from(&about.path)).or_default();
        file.lines = about.lines;
        file.problem = about.problem;
        file.first = about.first;
        for f in about.functions {
            let own = Function {
                lines: f.lines,
                ran: false,
            };
            file.functions.insert((f.line, f.name, 0), own);
        }
    }
    Ok(())
}

fn read_node(dir: &Path, place: &Place, files: &mut BTreeMap<PathBuf, FileCover>) -> Result<bool> {
    let mut any = false;
    for path in entries(dir, "coverage-") {
        let Ok(dump) = serde_json::from_slice::<v8::Dump>(&std::fs::read(&path)?) else {
            continue;
        };
        any |= v8::add(&dump, &|p| place.wants(p), files);
    }
    Ok(any)
}

/// Why there is nothing to say.
fn nothing(place: &Place, broken: &[(String, String)]) -> String {
    let mut text = String::from("the cases ran, and nothing told which lines of the original did.");
    if let Some((case, why)) = broken.first() {
        text.push_str(&format!(" `{case}`: {why}."));
    }
    let where_ = if place.originals.is_empty() {
        "in the folder of riir.toml: if it is somewhere else, say so with --original PATH"
            .to_string()
    } else {
        let all: Vec<_> = place.originals.iter().map(|o| place.shown(o)).collect();
        format!(
            "in {}: is that what `old` runs, and not a copy of it?",
            all.join(", ")
        )
    };
    text.push_str(&format!(
        "\n  - Only programs in Python 3.8 or later and Node.js can be watched, and not inside a container, with `python3 -I`, `-E` or `-S`, or when `old` itself sets PYTHONPATH or NODE_V8_COVERAGE (put it in [diff.env]). For any other, give what its coverage tool writes: --lcov lcov.info\n  - The original is looked for {where_}"
    ));
    text
}

fn about_the_run(broken: &[(String, String)], silent: &[String], all: usize) -> Vec<String> {
    let mut notes = Vec::new();
    if let Some((case, why)) = broken.first() {
        notes.push(format!(
            "{} of {all} case(s) did not end well, and may have run more than what is here, e.g. `{case}`: {why}",
            broken.len()
        ));
    }
    if let Some(first) = silent.first() {
        notes.push(format!(
            "{} of {all} case(s) told nothing, e.g. `{first}`: what they run is not here",
            silent.len()
        ));
    }
    notes
}

/// The stretches of lines of the file that did not run, in functions that did or in none.
fn stretches(path: &str, file: &FileCover, source: &[String]) -> Vec<Stretch> {
    let skipped: BTreeSet<u32> = file
        .functions
        .values()
        .filter(|f| !f.ran)
        .flat_map(|f| f.lines.iter().copied())
        .collect();
    let mut found: Vec<Stretch> = Vec::new();
    // Whether the line before, of those that can run, is in the last stretch.
    let mut open = false;
    for &line in &file.lines {
        if file.ran.contains(&line) || skipped.contains(&line) {
            open = false;
            continue;
        }
        if let Some(last) = found.last_mut().filter(|_| open) {
            last.last = line;
            last.lines += 1;
            continue;
        }
        open = true;
        let text = source.get(line as usize - 1).map_or("", |l| l.trim());
        found.push(Stretch {
            path: path.to_string(),
            first: line,
            last: line,
            lines: 1,
            text: text.chars().take(80).collect(),
        });
    }
    found
}

fn put_together(files: &BTreeMap<PathBuf, FileCover>, place: &Place) -> Report {
    let mut report = Report {
        from: String::new(),
        cases: 0,
        generated: 0,
        seed: None,
        lines: 0,
        lines_run: 0,
        functions: 0,
        functions_run: 0,
        files: Vec::new(),
        not_measured: 0,
        not_called: Vec::new(),
        not_run: Vec::new(),
        notes: Vec::new(),
    };
    let mut unread = Vec::new();
    for (path, file) in files {
        let shown = place.shown(path);
        // All of a function in the line that makes it: that line ran, and what it has did not.
        // One without a name is a small part of its line, such as `x => x` in a call.
        let short = file
            .functions
            .iter()
            .filter(|((_, name, _), f)| !f.ran && f.lines.len() == 1 && name != NAMELESS);
        let short: BTreeSet<u32> = short.flat_map(|(_, f)| f.lines.iter().copied()).collect();
        let ran = file.ran.difference(&short).count();
        if let Some(problem) = file.problem.as_ref().filter(|_| file.loaded) {
            unread.push(format!("{shown} ({problem})"));
        }
        // An empty `__init__.py`.
        if file.lines.is_empty() && file.loaded {
            continue;
        }
        report.lines += file.lines.len();
        report.lines_run += ran;
        if file.loaded {
            report.functions += file.functions.len();
            report.functions_run += file.functions.values().filter(|f| f.ran).count();
            let source = std::fs::read(path).unwrap_or_default();
            let source: Vec<String> = String::from_utf8_lossy(&source)
                .split('\n')
                .map(str::to_string)
                .collect();
            report.not_run.extend(stretches(&shown, file, &source));
            let silent = file.functions.iter().filter(|(_, f)| !f.ran);
            report
                .not_called
                .extend(silent.map(|((line, name, _), f)| NotCalled {
                    path: shown.clone(),
                    line: *line,
                    name: name.clone(),
                    lines: f.lines.len(),
                }));
        }
        report.files.push(File {
            path: shown,
            lines: file.lines.len(),
            lines_run: ran,
            loaded: file.loaded,
        });
    }
    report
        .not_called
        .sort_by_key(|f| std::cmp::Reverse(f.lines));
    report.not_run.sort_by_key(|s| std::cmp::Reverse(s.lines));
    report.not_measured = unread.len();
    if !unread.is_empty() {
        report.notes.push(format!(
            "ran and could not be measured, so they are not in the percentage: {}",
            unread.join(", ")
        ));
    }
    report
}
