//! Does the program reach a unit that passed? A port that nothing calls passes every check: the
//! cases run it through a driver, and the original's tests run the original.
//!
//! What can be read without running anything, since the pin: are the unit's files gone, does their
//! code name the port now, does nothing import them any more, or did the build stop naming them?
//! An edit is no sign. None of the four proves that the port runs, and none found does not prove
//! that it cannot. The text says which was seen.

use super::state::{State, Status};
use super::still;
use crate::contract;
use crate::guard::Snapshot;
use crate::lang::Lang;
use crate::scan::{ScanReport, Unit, named_imports};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::LazyLock;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reach {
    /// What was seen to change.
    Used(String),
    /// Nothing uses the unit and the contract runs it: the port is the program.
    Whole,
    Unused,
    /// Why nothing can say.
    Unknown(String),
}

/// A passed unit that the program was not seen to reach, or that nobody could tell about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NotInUse {
    pub unit: String,
    pub why: String,
}

pub const UNUSED: &str = "no sign of it since the pin: its files are there, their code does not name the port or newly import a module that does, what imported it was not seen to stop, and no build file stopped naming it. Code that never runs cannot be told from code that does. A program rewritten whole needs no sign when it is pinned as one unit (`unit pin <name> --whole`) that nothing outside uses, `Cargo.toml` is at the project's root and `new` runs what it builds";

/// Files that say what is compiled and linked.
const BUILD_FILES: &[&str] = &[
    "Makefile",
    "makefile",
    "GNUmakefile",
    "Makefile.am",
    "CMakeLists.txt",
    "meson.build",
    "BUILD",
    "BUILD.bazel",
    "configure.ac",
    "setup.py",
    "setup.cfg",
    "pyproject.toml",
    "package.json",
    "binding.gyp",
    "build.sh",
    "build.rs",
];
const BUILD_ENDS: &[&str] = &["mk", "cmake", "vcxproj", "gemspec"];
const HEADERS: &[&str] = &["h", "hh", "hpp", "hxx"];
/// Where an import is what links one file to another. In C a declaration is enough, and in Go,
/// Java or C# a file of the same package needs none.
const IMPORTED: &[&str] = &["py", "js", "jsx", "ts", "tsx", "mjs", "cjs", "pl", "pm"];
const INTERPRETERS: &[&str] = &[
    "python", "python3", "node", "perl", "ruby", "sh", "bash", "java", "deno", "bun", "php",
];

fn base_name(path: &str) -> &str {
    path.rsplit('/').next().unwrap_or(path)
}

fn ending(path: &str) -> &str {
    base_name(path).rsplit_once('.').map_or("", |(_, end)| end)
}

fn is_build_file(path: &str) -> bool {
    BUILD_FILES.contains(&base_name(path)) || BUILD_ENDS.contains(&ending(path))
}

fn is_test(path: &str) -> bool {
    let name = base_name(path);
    path.split('/')
        .rev()
        .skip(1)
        .any(|d| matches!(d, "test" | "tests" | "__tests__" | "spec"))
        || name.starts_with("test_")
        || ["_test.", ".test.", ".spec."]
            .iter()
            .any(|p| name.contains(p))
}

/// Is `word` in `text`, not as a part of a longer name?
fn has_word(text: &str, word: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(word)
        .any(|(at, _)| !text[..at].ends_with(part) && !text[at + word.len()..].starts_with(part))
}

/// Does the text of a build file name this source file, or its object?
fn builds(text: &str, file: &str) -> bool {
    let base = base_name(file);
    let stem = base.split('.').next().unwrap_or(base);
    [base.to_string(), format!("{stem}.o"), format!("{stem}.obj")]
        .iter()
        .any(|w| has_word(text, w))
}

/// Is each program that the command line starts one that Cargo built (`target/…`), or `cargo run`?
/// An interpreter or a script may still run the original.
fn runs_a_built_program(command: &str) -> bool {
    let words = crate::options::shell_words(command);
    // `a; b` written as `a;` hides where the next program starts.
    let glued = |w: &String| w.contains([';', '|', '`']) && !matches!(w.as_str(), "|" | "||" | ";");
    if words.iter().any(glued) {
        return false;
    }
    let mut ran = false;
    let segments = words.split(|w| matches!(w.as_str(), "&&" | "||" | "|" | ";"));
    for segment in segments {
        let mut words = segment.iter().skip_while(|w| w.contains('='));
        let Some(program) = words.next() else {
            continue;
        };
        if program == "cd" {
            continue;
        }
        let built = program.starts_with("target/") || program.contains("/target/");
        let cargo = program == "cargo" && words.any(|w| w == "run");
        let script = program.ends_with(".sh") || program.ends_with(".py");
        if !(built && !script || cargo) {
            return false;
        }
        ran = true;
    }
    ran
}

/// Does the code name this file as a module, other than in an import: `pkg.a.f()`, or
/// `"pkg.a:main"` in a manifest?
fn mentions(text: &str, file: &str) -> bool {
    let stem = named_imports::without_ending(file);
    let stem = stem
        .strip_suffix("/__init__")
        .or_else(|| stem.strip_suffix("/index"))
        .unwrap_or(stem);
    let mut parts = stem.rsplit('/');
    let (Some(name), Some(parent)) = (parts.next(), parts.next()) else {
        return false;
    };
    has_word(text, &format!("{parent}.{name}")) || has_word(text, &format!("{parent}/{name}"))
}

/// What the code of a file says of the port: an import of one of its names, or the path of what
/// it builds.
fn port_signs(
    code: &str,
    path: &str,
    ports: &BTreeSet<String>,
    crates: &[String],
) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for target in named_imports::targets(code, path) {
        // The loader that napi-rs writes in the folder of the crate: `require('../port')`.
        let loader = |folder: &&String| {
            let rest = target.strip_prefix(folder.as_str());
            matches!(rest, Some("" | "/index" | "/index.node"))
        };
        found.extend(crates.iter().find(loader).cloned());
        found.extend(
            target
                .split('/')
                .filter(|p| ports.contains(*p))
                .map(String::from),
        );
    }
    found.extend(built_signs(code, ports));
    found
}

/// The names of `ports` whose built program or library has its path in the code.
fn built_signs(code: &str, ports: &BTreeSet<String>) -> BTreeSet<String> {
    let named = |name: &&String| in_target(code, name) || library(code, name);
    ports.iter().filter(named).cloned().collect()
}

fn in_target(code: &str, name: &str) -> bool {
    ["release", "debug"]
        .iter()
        .any(|profile| code.contains(&format!("target/{profile}/{name}")))
}

fn library(code: &str, name: &str) -> bool {
    [
        format!("lib{name}.so"),
        format!("lib{name}.dylib"),
        format!("{name}.dll"),
        format!("{name}.node"),
    ]
    .iter()
    .any(|file| code.contains(file.as_str()))
}

fn git_list(dir: &Path, args: &[&str]) -> Option<Vec<String>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()
        .filter(|o| o.status.success())?;
    Some(
        String::from_utf8_lossy(&out.stdout)
            .split('\0')
            .filter(|p| !p.is_empty())
            .map(String::from)
            .collect(),
    )
}

/// The files that git has or would take.
fn project_files(dir: &Path) -> Vec<String> {
    let list = [
        "ls-files",
        "-z",
        "--cached",
        "--others",
        "--exclude-standard",
    ];
    git_list(dir, &list).unwrap_or_default()
}

fn crate_folders(files: &[String]) -> Vec<String> {
    files
        .iter()
        .filter_map(|f| f.strip_suffix("/Cargo.toml").map(String::from))
        .collect()
}

/// A file as it was at the base, if it was there.
type AtBase<'a> = dyn Fn(&str) -> Result<Option<Vec<u8>>, String> + 'a;

/// The names of the port, to tell the files that call it.
pub(crate) struct Ports {
    /// Those that no file of the original has: an import of another one says nothing.
    names: BTreeSet<String>,
    /// All of them, for the paths of what is built.
    all: BTreeSet<String>,
    crates: Vec<String>,
    files: Vec<String>,
}

impl Ports {
    pub(crate) fn of(dir: &Path) -> Self {
        let files = project_files(dir);
        let all = port_names(dir, &files);
        let mut names = all.clone();
        for file in files.iter().filter(|f| IMPORTED.contains(&ending(f))) {
            for part in named_imports::without_ending(file).split('/') {
                names.remove(part);
            }
        }
        Self {
            names,
            all,
            crates: crate_folders(&files),
            files,
        }
    }

    /// `before` is the code it had: a library there with a name that the original has too is the
    /// original's own.
    fn named_in(&self, code: &str, file: &str, before: &str) -> bool {
        // `os.path.join("target", "debug", "port")`, `Path("target") / "debug" / "port"`.
        static JOINED: LazyLock<regex::Regex> = LazyLock::new(|| {
            regex::Regex::new(r#"["']\)?\s*[,/]\s*["']"#).expect("a fixed pattern")
        });
        !port_signs(code, file, &self.names, &self.crates).is_empty()
            || self.all.iter().any(|name| {
                in_target(code, name)
                    || in_target(&JOINED.replace_all(code, "/"), name)
                    || (library(code, name) && !library(before, name))
            })
    }

    /// Whether the code of `file` names the port, or imports a file that does and that it did not
    /// import before. `base` gives a file as it was, if it was there.
    pub(crate) fn called_by(&self, dir: &Path, file: &str, base: &AtBase) -> Result<bool, String> {
        let code = |f: &str| {
            let text = std::fs::read(dir.join(f)).ok()?;
            Some(named_imports::code(&text, f))
        };
        let Some(own) = code(file) else {
            return Ok(false);
        };
        let before = named_imports::code(&base(file)?.unwrap_or_default(), file);
        if self.named_in(&own, file, &before) {
            return Ok(true);
        }
        let targets = named_imports::targets(&own, file);
        let had = named_imports::targets(&before, file);
        let finds = |all: &[String], f: &str| all.iter().any(|t| named_imports::finds(t, f, file));
        for f in self
            .files
            .iter()
            .filter(|f| *f != file && finds(&targets, f))
        {
            let was = base(f)?;
            // `lib/helpers/__init__.py` in the place of `lib/helpers.py` is imported as before.
            if was.is_some() && finds(&had, f) {
                continue;
            }
            let was = named_imports::code(&was.unwrap_or_default(), f);
            if code(f).is_some_and(|c| self.named_in(&c, f, &was)) {
                return Ok(true);
            }
        }
        Ok(false)
    }
}

/// The files of the project that differ from the commit, as they are on disk.
fn changed_since(dir: &Path, pin: &str) -> Option<Vec<String>> {
    let args = ["diff", "--no-ext-diff", "--no-textconv", "--no-renames"];
    let tail = ["--name-only", "--relative", "-z", pin, "--"];
    git_list(dir, &[&args[..], &tail].concat())
}

/// The files at the oldest pin of the migration.
fn at_first_pin(dir: &Path, st: &State) -> BTreeSet<String> {
    let pins: Vec<&str> = st
        .unit
        .values()
        .flat_map(|e| {
            e.pin
                .iter()
                .chain(e.reopened.iter().map(|r| &r.pin))
                .map(String::as_str)
        })
        .collect();
    if pins.is_empty() {
        return BTreeSet::new();
    }
    let args = ["merge-base", "--octopus"];
    let Some(first) = git_list(dir, &[&args[..], &pins].concat()) else {
        return BTreeSet::new();
    };
    let first = first.concat();
    let tree = [
        "ls-tree",
        "-r",
        "--name-only",
        "-z",
        first.trim(),
        "--",
        ".",
    ];
    git_list(dir, &tree)
        .unwrap_or_default()
        .into_iter()
        .collect()
}

/// The names the port goes by: its packages, libraries, programs and Python modules.
fn port_names(dir: &Path, files: &[String]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    let module = regex::Regex::new(
        r#"#\[pymodule[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*(?:pub\s+)?(?:fn|mod)\s+(\w+)|module-name\s*=\s*"(?:[\w.]*\.)?(\w+)"|#\[pyo3\(name\s*=\s*"(\w+)""#,
    )
    .expect("a fixed pattern");
    for file in files {
        let base = base_name(file);
        if !(base == "Cargo.toml" || base == "pyproject.toml" || ending(file) == "rs") {
            continue;
        }
        let Ok(text) = std::fs::read_to_string(dir.join(file)) else {
            continue;
        };
        for c in module.captures_iter(&text) {
            names.extend(c.iter().skip(1).flatten().map(|m| m.as_str().to_string()));
        }
        if base != "Cargo.toml" {
            continue;
        }
        let Ok(manifest) = text.parse::<toml::Table>() else {
            continue;
        };
        let bins = manifest.get("bin").and_then(|b| b.as_array());
        let tables = ["package", "lib"]
            .iter()
            .filter_map(|k| manifest.get(*k))
            .chain(bins.into_iter().flatten());
        for name in tables.filter_map(|t| t.get("name")?.as_str()) {
            names.extend([name.to_string(), name.replace('-', "_")]);
        }
    }
    names
}

/// The units of a state entry: the cycle it is, or the one.
fn members<'a>(st: &'a State, id: &'a str) -> Vec<&'a str> {
    let more = st.unit.get(id).map(|e| e.members.as_slice());
    std::iter::once(id)
        .chain(more.unwrap_or_default().iter().map(String::as_str))
        .collect()
}

fn files_of(st: &State, r: &ScanReport, id: &str) -> Vec<String> {
    let ids = members(st, id);
    let mut files: BTreeSet<String> = st
        .unit
        .get(id)
        .into_iter()
        .flat_map(|e| e.sources.iter().chain(&e.files))
        .cloned()
        .collect();
    let scanned = r.units.iter().filter(|u| ids.contains(&u.id.as_str()));
    files.extend(scanned.flat_map(|u| u.files.iter().cloned()));
    files.into_iter().collect()
}

struct Project<'a> {
    dir: &'a Path,
    r: &'a ScanReport,
    /// The frozen copy, `[gate] original`.
    original: Option<PathBuf>,
    /// The commands for the original and for the port.
    old: String,
    new: String,
    /// The files that git has or would take.
    files: Vec<String>,
    ports: BTreeSet<String>,
    /// The files that the original had, as far as can be told.
    before: BTreeSet<String>,
    /// The folders of the port's crates, other than the project's own.
    crates: Vec<String>,
}

impl<'a> Project<'a> {
    fn read(dir: &'a Path, st: &State, r: &'a ScanReport) -> Self {
        let file = std::fs::read_to_string(dir.join(contract::FILE))
            .ok()
            .and_then(|t| contract::raw(&t).ok());
        let original = file.as_ref().and_then(|f| f.gate.original.clone());
        let line = |l: Option<&String>| l.cloned().unwrap_or_default();
        let old = line(file.as_ref().and_then(|f| f.diff.old.as_ref()));
        let new = line(file.as_ref().and_then(|f| f.diff.new.as_ref()));
        let files = project_files(dir);
        let mut ports = port_names(dir, &files);
        // A name that the original has too says nothing: a crate called after the package.
        for file in r.units.iter().flat_map(|u| &u.files) {
            for part in named_imports::without_ending(file).split('/') {
                ports.remove(part);
            }
        }
        // The frozen copy says what the original had; without one, the oldest pin does.
        let mut before: BTreeSet<String> = files
            .iter()
            .filter_map(|f| {
                let rest = Path::new(f).strip_prefix(original.as_deref()?).ok()?;
                Some(rest.to_string_lossy().into_owned())
            })
            .collect();
        if before.is_empty() {
            before = at_first_pin(dir, st);
        }
        Self {
            dir,
            before,
            r,
            original,
            old,
            new,
            crates: crate_folders(&files),
            files,
            ports,
        }
    }

    /// Nothing uses it, the command for the port runs none of the original, and the command for the
    /// original runs it: by naming a file of it or of the frozen copy, as a module, or as the
    /// program that its `main` builds.
    fn is_whole(&self, ids: &[&str], files: &[String]) -> bool {
        let used = self.used_outside(ids);
        let runs_original = crate::scan::named_files(self.dir, &self.new)
            .iter()
            .any(|n| self.r.units.iter().any(|u| u.files.contains(n)));
        if used || runs_original {
            return false;
        }
        let copy = |named: &str, file: &str| {
            self.original
                .as_deref()
                .and_then(|o| Path::new(named).strip_prefix(o).ok())
                .is_some_and(|rest| !rest.as_os_str().is_empty() && Path::new(file).ends_with(rest))
        };
        let named = crate::scan::named_files(self.dir, &self.old);
        if named
            .iter()
            .any(|n| files.iter().any(|f| f == n || copy(n, f)))
        {
            return true;
        }
        let words: Vec<&str> = self.old.split_whitespace().collect();
        let Some(program) = words.first() else {
            return false;
        };
        let program = base_name(program);
        // `python3 -m tool`, `python3 tool`, `node .`, `java Main`.
        let module = words.windows(2).find(|w| w[0] == "-m").map(|w| w[1]);
        let folder = INTERPRETERS
            .contains(&program)
            .then(|| words.get(1))
            .flatten()
            .map(|w| w.trim_start_matches("./").trim_end_matches('/'));
        let entries = [
            module.map(|m| m.replace('.', "/")),
            folder.map(String::from),
        ];
        if entries.into_iter().flatten().any(|m| {
            let m = if m == "." {
                String::new()
            } else {
                format!("{m}/")
            };
            let file = m.trim_end_matches('/');
            files.iter().any(|f| {
                f == &format!("{m}__main__.py")
                    || f == &format!("{m}index.js")
                    || f == &format!("{file}.py")
                    || (program == "java" && f == &format!("{file}.java"))
            })
        }) {
            return true;
        }
        // A built program: `./old_tool`. The port is one too, and the unit has the `main`.
        let built = !INTERPRETERS.contains(&program)
            && (self.new.contains("target/") || self.new.starts_with("cargo "));
        built
            && files.iter().any(|f| {
                matches!(ending(f), "c" | "cc" | "cpp" | "cxx" | "go")
                    && std::fs::read(self.dir.join(f)).is_ok_and(|t| {
                        let code = named_imports::code(&t, f);
                        regex::Regex::new(r"(?m)^\s*(?:(?:int|void)\s+|func\s+)?main\s*\(")
                            .is_ok_and(|r| r.is_match(&code))
                    })
            })
    }

    /// Nothing outside the whole program's unit uses it, and `new` runs what Cargo builds: the
    /// port is the program, however `old` reaches the original (a driver, the frozen copy).
    fn replaced_by_the_build(&self, ids: &[&str]) -> bool {
        let runs_original = crate::scan::named_files(self.dir, &self.new)
            .iter()
            .any(|n| {
                self.r.units.iter().any(|u| u.files.contains(n))
                    || self
                        .original
                        .as_ref()
                        .is_some_and(|o| Path::new(n).starts_with(o))
            });
        !self.used_outside(ids)
            && !runs_original
            && self.dir.join("Cargo.toml").is_file()
            && runs_a_built_program(&self.new)
    }

    fn used_outside(&self, ids: &[&str]) -> bool {
        self.r.units.iter().any(|u: &Unit| {
            !ids.contains(&u.id.as_str()) && u.depends_on.iter().any(|d| ids.contains(&d.as_str()))
        })
    }

    /// A file that may import a unit: code of the program, not a test, a driver or the copy.
    fn is_caller(&self, path: &str) -> bool {
        let left = self
            .r
            .left_out
            .iter()
            .any(|l| Path::new(path).starts_with(&l.file));
        let original = self
            .original
            .as_deref()
            .is_some_and(|o| Path::new(path).starts_with(o));
        !left
            && !original
            && !is_test(path)
            && Lang::from_path(Path::new(path)).is_some_and(|l| l != Lang::Rust)
    }

    /// One level of indirection: the file newly imports a module of the program that names the
    /// port, such as the one that loads the extension. A file the original had is not one: an
    /// import of another ported unit says nothing about this one.
    fn through_a_module(
        &self,
        file: &str,
        now: &str,
        before: &str,
        files: &[String],
    ) -> Option<(&str, String)> {
        let then = named_imports::targets(before, file);
        let now = named_imports::targets(now, file);
        self.files
            .iter()
            .filter(|m| !files.contains(m) && self.is_caller(m))
            .filter(|m| !self.before.iter().any(|f| Path::new(m).ends_with(f)))
            .filter(|m| {
                now.iter().any(|t| named_imports::names(t, m))
                    && !then.iter().any(|t| named_imports::names(t, m))
            })
            .find_map(|m| {
                let signs = port_signs(&self.code_of(m)?, m, &self.ports, &self.crates);
                Some((m.as_str(), signs.into_iter().next()?))
            })
    }

    fn code_of(&self, path: &str) -> Option<String> {
        let text = std::fs::read(self.dir.join(path)).ok()?;
        Some(named_imports::code(&text, path))
    }

    /// Positive evidence that the program no longer runs the unit as it did: its files are gone,
    /// its code names the port, nothing imports it any more, or the build no longer names it. An
    /// edit is none of these.
    fn seen(&self, pin: &str, ids: &[&str], files: &[String]) -> Result<Option<String>, String> {
        let base = Snapshot::open(self.dir, pin).map_err(|e| format!("{e:#}"))?;
        let was = |p: &str| base.read(Path::new(p)).map_err(|e| format!("{e:#}"));
        let mut then = Vec::new();
        for file in files {
            if let Some(before) = was(file)? {
                then.push((file.as_str(), before));
            }
        }
        if then.is_empty() {
            return Ok(None);
        }
        let shown = then
            .iter()
            .map(|(f, _)| format!("`{f}`"))
            .collect::<Vec<_>>()
            .join(", ");
        let mut sources: Vec<&str> = then.iter().map(|(f, _)| *f).collect();
        if sources.iter().any(|f| !HEADERS.contains(&ending(f))) {
            sources.retain(|f| !HEADERS.contains(&ending(f)));
        }
        if sources.iter().all(|f| !self.dir.join(f).is_file()) {
            return Ok(Some(format!("{shown}: gone since the pin")));
        }
        for (file, before) in &then {
            let Some(now) = self.code_of(file) else {
                continue;
            };
            let code_before = named_imports::code(before, file);
            if let Some((module, name)) = self.through_a_module(file, &now, &code_before, files) {
                return Ok(Some(format!(
                    "`{file}` imports `{module}` since the pin, which names the port `{name}`"
                )));
            }
            let before = port_signs(&code_before, file, &self.ports, &self.crates);
            if let Some(name) = port_signs(&now, file, &self.ports, &self.crates)
                .difference(&before)
                .next()
            {
                return Ok(Some(format!(
                    "`{file}` names the port `{name}` since the pin"
                )));
            }
        }
        let changed = changed_since(self.dir, pin).ok_or("git cannot say what changed")?;
        let at_pin = |path: &str| -> Result<Option<String>, String> {
            Ok(was(path)?.map(|t| named_imports::code(&t, path)))
        };

        // The build: no build file names a source of it now, and one did.
        let built_now: Vec<(&str, String)> = self
            .files
            .iter()
            .filter(|p| is_build_file(p))
            .filter_map(|p| Some((p.as_str(), self.code_of(p)?)))
            .collect();
        // What each held at the pin, to tell a pattern that is new from one that was there.
        let mut by_pattern = false;
        for (path, now) in built_now.iter().filter(|(_, t)| t.contains("*.")) {
            let before = at_pin(path)?.unwrap_or_default();
            by_pattern |= sources
                .iter()
                .any(|f| still::takes_by_pattern(now, &before, path, f));
        }
        if !by_pattern
            && sources
                .iter()
                .all(|f| !built_now.iter().any(|(_, t)| builds(t, f)))
        {
            for path in changed.iter().filter(|p| is_build_file(p)) {
                let Some(before) = at_pin(path)? else {
                    continue;
                };
                if sources.iter().any(|f| builds(&before, f)) {
                    return Ok(Some(format!(
                        "`{path}` named {shown} at the pin, and no build file does now"
                    )));
                }
            }
        }

        // The imports: every caller together, and none is left.
        if !sources.iter().all(|f| IMPORTED.contains(&ending(f))) {
            return Ok(None);
        }
        let caller = |p: &str| !files.iter().any(|f| f == p) && self.is_caller(p);
        let imports = |code: &str, path: &str| {
            named_imports::targets(code, path)
                .iter()
                .any(|t| sources.iter().any(|f| named_imports::names(t, f)))
        };
        let named = |code: &str, path: &str| {
            sources
                .iter()
                .any(|f| mentions(code, f) || still::loads_by_name(code, path, f))
        };
        let imported = self.files.iter().filter(|p| caller(p)).any(|path| {
            self.code_of(path)
                .is_some_and(|c| imports(&c, path) || named(&c, path))
        }) || still::depended_on(&self.r.units, ids, caller)
            || built_now
                .iter()
                .any(|(_, t)| sources.iter().any(|f| mentions(t, f)));
        if imported {
            return Ok(None);
        }
        for path in changed.iter().filter(|p| caller(p)) {
            if at_pin(path)?.is_some_and(|c| imports(&c, path)) {
                return Ok(Some(format!(
                    "`{path}` imported {shown} at the pin, and no file of the program does now"
                )));
            }
        }
        Ok(None)
    }

    fn reach(&self, st: &State, id: &str) -> Reach {
        let files = files_of(st, self.r, id);
        let whole = st.unit.get(id).is_some_and(super::whole::is_one);
        let is_program = if whole {
            self.replaced_by_the_build(&members(st, id))
        } else {
            self.is_whole(&members(st, id), &files)
        };
        if is_program {
            return Reach::Whole;
        }
        let Some(pin) = st.unit.get(id).and_then(|e| e.pin.as_deref()) else {
            return Reach::Unknown("it has no pin to compare with".into());
        };
        if files.is_empty() {
            return Reach::Unknown("the scan no longer says which files it had".into());
        }
        match self.seen(pin, &members(st, id), &files) {
            Ok(Some(how)) => Reach::Used(how),
            Ok(None) => Reach::Unused,
            Err(why) => Reach::Unknown(why),
        }
    }
}

/// Every unit that passed, and `judged`, the one the gate looks at now.
pub fn of_passed(
    dir: &Path,
    st: &State,
    r: &ScanReport,
    judged: Option<&str>,
) -> BTreeMap<String, Reach> {
    let project = Project::read(dir, st, r);
    let ids: BTreeSet<&str> = st.passed_leads().chain(judged).collect();
    let mut all: BTreeMap<String, Reach> = ids
        .iter()
        .map(|id| (id.to_string(), project.reach(st, id)))
        .collect();
    through_whole(st, r, &mut all);
    all
}

/// The units that are a `__init__.py` of a folder above a file of `u`: Python runs them with it.
fn packages_of<'a>(r: &'a ScanReport, u: &'a Unit) -> impl Iterator<Item = &'a String> {
    let above = |init: &str| {
        init.strip_suffix("__init__.py")
            .is_some_and(|folder| u.files.iter().any(|f| f != init && f.starts_with(folder)))
    };
    r.units
        .iter()
        .filter(move |p| p.id != u.id && p.files.iter().any(|f| above(f)))
        .map(|p| &p.id)
}

/// A whole program that passed is the program: what it is made of runs with it.
fn through_whole(st: &State, r: &ScanReport, all: &mut BTreeMap<String, Reach>) {
    let mut needed: Vec<String> = all
        .iter()
        .filter(|(id, reach)| **reach == Reach::Whole && st.status(id) == Status::Passed)
        .flat_map(|(id, _)| members(st, id).into_iter().map(String::from))
        .collect();
    let mut seen = BTreeSet::new();
    while let Some(id) = needed.pop() {
        let Some(u) = r.units.iter().find(|u| u.id == id) else {
            continue;
        };
        for dep in u.depends_on.iter().chain(packages_of(r, u)) {
            if !seen.insert(dep.clone()) {
                continue;
            }
            if let Some(reach @ (Reach::Unused | Reach::Unknown(_))) = all.get_mut(dep) {
                *reach = Reach::Used(format!("the program {id}, which needs it, passed whole"));
            }
            needed.push(dep.clone());
        }
    }
}

/// The passed units to say are not in use. Where nothing can tell now, what the gate saw stands.
pub fn not_in_use(dir: &Path, st: &State, r: &ScanReport) -> Vec<NotInUse> {
    of_passed(dir, st, r, None)
        .into_iter()
        .filter_map(|(unit, reach)| {
            let seen = st.unit.get(&unit).and_then(|e| e.in_use);
            let why = match reach {
                Reach::Unused => UNUSED.to_string(),
                Reach::Unknown(why) if seen != Some(true) => format!("could not tell: {why}"),
                _ => return None,
            };
            Some(NotInUse { unit, why })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_interpreter_or_a_script_is_no_built_program() {
        for command in [
            "./target/release/drv {}",
            "cd port && ./target/debug/drv {} 2>&1",
            "cargo run -q -- {}",
            "A=1 {root}/target/release/drv {}",
        ] {
            assert!(runs_a_built_program(command), "{command}");
        }
        for command in [
            "python3 port/shim.py {}",
            "sh run.sh {}",
            "./run.sh {}",
            "./target/release/gen | python3 judge.py",
            "cargo build; ./drv",
            "true; ./target/release/drv",
            "",
        ] {
            assert!(!runs_a_built_program(command), "{command}");
        }
    }

    #[test]
    fn a_build_names_a_file_or_its_object() {
        assert!(builds("tool: a.o c.o\n", "src/a.c"));
        assert!(!builds("LIBS = libport.a\n", "src/a.c"));
        // `keywords = [...]` of a manifest is not `keywords.py`.
        assert!(!builds("keywords = []\n", "p/keywords.py"));
    }

    #[test]
    fn a_name_of_the_port_is_an_import_or_what_it_builds() {
        let ports = BTreeSet::from(["_rs".to_string()]);
        let signs = |t: &str| !port_signs(t, "a.py", &ports, &[]).is_empty();
        assert!(signs("from _rs import one\n"));
        assert!(signs("run(['target/release/_rs'])\n"));
        assert!(!signs(
            "try:\n    import _rs_nothing\nexcept ImportError:\n    pass\n"
        ));
        assert!(!signs("print('_rs')\n"));
    }
}
