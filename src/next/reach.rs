//! Does the program reach a unit that passed? A port that nothing calls passes every check: the
//! cases run it through a driver, and the original's tests run the original.
//!
//! What can be read without running anything: since the pin, did the unit's own files change, did
//! what imported it stop, or did the build that compiled it? None of the three proves that the
//! port runs, and none of them found does not prove that it cannot. The text says which was seen.

use super::state::{State, Status};
use crate::contract;
use crate::guard::Snapshot;
use crate::lang::Lang;
use crate::scan::{ScanReport, Unit};
use serde::Serialize;
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::process::Command;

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

pub const UNUSED: &str = "its files did not change since the pin, nothing that imported it stopped, and no build file changed what it says of them";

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
];
const BUILD_ENDS: &[&str] = &["mk", "cmake", "vcxproj", "gemspec"];

fn is_build_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    BUILD_FILES.contains(&name)
        || name
            .rsplit_once('.')
            .is_some_and(|(_, end)| BUILD_ENDS.contains(&end))
}

fn is_test(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    path.split('/')
        .rev()
        .skip(1)
        .any(|d| matches!(d, "test" | "tests" | "__tests__" | "spec"))
        || name.starts_with("test_")
        || ["_test.", ".test.", ".spec."]
            .iter()
            .any(|p| name.contains(p))
}

/// The lines that do something, as far as their start says: a comment added to a file is no wiring.
fn code_lines(text: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(text)
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .filter(|l| {
            !["//", "/*", "* ", "--"].iter().any(|c| l.starts_with(c))
                && (!l.starts_with('#') || l.starts_with("#include") || l.starts_with("#define"))
        })
        .map(String::from)
        .collect()
}

/// Is `word` in `line`, not as a part of a longer name?
fn has_word(line: &str, word: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    line.match_indices(word)
        .any(|(at, _)| !line[..at].ends_with(part) && !line[at + word.len()..].starts_with(part))
}

fn is_import(line: &str) -> bool {
    ["import ", "from ", "#include", "use ", "require", "load "]
        .iter()
        .any(|s| line.starts_with(s))
        || ["require(", "import(", " require ", " from "]
            .iter()
            .any(|s| line.contains(s))
}

/// What an import calls a file: its name, or its folder's for `__init__.py` or `index.js`; and the
/// folder, when another file of the project has the same name.
struct Name {
    name: String,
    folder: Option<String>,
}

fn name_of(file: &str, all: &[&str]) -> Option<Name> {
    let stem = |f: &str| {
        let mut parts = f.rsplit('/');
        let name = parts.next()?;
        let name = name.split('.').next().unwrap_or(name);
        if matches!(name, "__init__" | "mod" | "index") {
            let folder = parts.next()?;
            return Some((folder.to_string(), parts.next().map(String::from)));
        }
        Some((name.to_string(), parts.next().map(String::from)))
    };
    let (name, folder) = stem(file)?;
    let shared = all
        .iter()
        .any(|o| *o != file && stem(o).is_some_and(|s| s.0 == name));
    Some(Name {
        name,
        folder: folder.filter(|_| shared),
    })
}

/// What a line imports, one by one, so that a list in another order is the same: each name of a
/// Python import with where it is from, and any other import line whole.
fn taken(line: &str) -> Vec<String> {
    let (from, names) = match line.strip_prefix("from ") {
        Some(rest) => match rest.split_once(" import ") {
            Some((from, names)) => (from.trim(), names),
            None => return vec![line.to_string()],
        },
        None => match line.strip_prefix("import ") {
            Some(names) if !names.contains(['"', '\'', '{', '*', ';', '(']) => ("", names),
            _ => return vec![line.to_string()],
        },
    };
    names
        .split(',')
        .map(|n| n.trim().trim_matches(['(', ')']).trim())
        .filter(|n| !n.is_empty())
        .map(|n| format!("from {from} import {n}"))
        .collect()
}

/// Is something that a file at `path` imported at the pin, and that names the unit's file, not
/// imported as it was?
fn dropped(before: &[String], now: &[String], name: &Name, path: &str) -> bool {
    let imports = |lines: &[String]| -> BTreeSet<String> {
        lines
            .iter()
            .filter(|l| is_import(l))
            .flat_map(|l| taken(l))
            .filter(|l| has_word(l, &name.name))
            .filter(|l| {
                name.folder.as_deref().is_none_or(|folder| {
                    has_word(l, folder)
                        // A relative import from the same folder does not name it.
                        || path.rsplit('/').nth(1) == Some(folder)
                            && (l.starts_with("from .") || l.contains("\"./") || l.contains("'./"))
                })
            })
            .collect()
    };
    !imports(before).is_subset(&imports(now))
}

/// Do the lines of a build file that changed name this file, or its object?
fn linked(before: &[String], now: &[String], file: &str) -> bool {
    let base = file.rsplit('/').next().unwrap_or(file);
    let stem = base.split('.').next().unwrap_or(base);
    let words = [base.to_string(), format!("{stem}.o"), format!("{stem}.obj")];
    let mut left: BTreeMap<&str, i64> = BTreeMap::new();
    for l in before {
        *left.entry(l).or_default() += 1;
    }
    for l in now {
        *left.entry(l).or_default() -= 1;
    }
    left.iter()
        .any(|(line, n)| *n != 0 && words.iter().any(|w| has_word(line, w)))
}

/// The files of the project that differ from the commit, as they are on disk.
fn changed_since(dir: &Path, pin: &str) -> Option<Vec<String>> {
    let out = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["diff", "--no-ext-diff", "--no-textconv", "--no-renames"])
        .args(["--name-only", "--relative", "-z", pin, "--"])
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
    /// What the command for the original runs.
    old: Vec<String>,
}

impl<'a> Project<'a> {
    fn read(dir: &'a Path, r: &'a ScanReport) -> Self {
        let file = std::fs::read_to_string(dir.join(contract::FILE))
            .ok()
            .and_then(|t| contract::raw(&t).ok());
        let original = file.as_ref().and_then(|f| f.gate.original.clone());
        let line = file.and_then(|f| f.diff.old);
        let old = line.map_or_else(Vec::new, |l| crate::scan::named_files(dir, &l));
        Self {
            dir,
            r,
            original,
            old,
        }
    }

    /// Nothing uses it, and the command for the original names a file of it, or the file of the
    /// frozen copy that it was taken from.
    fn is_whole(&self, ids: &[&str], files: &[String]) -> bool {
        let used = self.r.units.iter().any(|u: &Unit| {
            !ids.contains(&u.id.as_str()) && u.depends_on.iter().any(|d| ids.contains(&d.as_str()))
        });
        let copy = |named: &str, file: &str| {
            self.original
                .as_deref()
                .and_then(|o| Path::new(named).strip_prefix(o).ok())
                .is_some_and(|rest| !rest.as_os_str().is_empty() && Path::new(file).ends_with(rest))
        };
        !used
            && self
                .old
                .iter()
                .any(|n| files.iter().any(|f| f == n || copy(n, f)))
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

    fn seen(&self, pin: &str, files: &[String]) -> Result<Option<String>, String> {
        let base = Snapshot::open(self.dir, pin).map_err(|e| format!("{e:#}"))?;
        let was = |p: &str| base.read(Path::new(p)).map_err(|e| format!("{e:#}"));
        for file in files {
            let Some(before) = was(file)? else {
                continue;
            };
            match std::fs::read(self.dir.join(file)) {
                Err(_) => return Ok(Some(format!("`{file}` is gone since the pin"))),
                Ok(now) if code_lines(&before) != code_lines(&now) => {
                    return Ok(Some(format!("`{file}` changed since the pin")));
                }
                Ok(_) => {}
            }
        }
        let changed = changed_since(self.dir, pin).ok_or("git cannot say what changed")?;
        let all: Vec<&str> = self
            .r
            .units
            .iter()
            .flat_map(|u| u.files.iter().map(String::as_str))
            .collect();
        let others = changed.iter().filter(|p| !files.contains(p));
        for path in others {
            let build = is_build_file(path);
            if !build && !self.is_caller(path) {
                continue;
            }
            let (Some(before), Ok(now)) = (was(path)?, std::fs::read(self.dir.join(path))) else {
                continue;
            };
            let (before, now) = (code_lines(&before), code_lines(&now));
            for file in files {
                if build && linked(&before, &now, file) {
                    return Ok(Some(format!(
                        "`{path}` changed what it says of `{file}` since the pin"
                    )));
                }
                if !build && name_of(file, &all).is_some_and(|n| dropped(&before, &now, &n, path)) {
                    return Ok(Some(format!(
                        "`{path}` no longer imports `{file}` as at the pin"
                    )));
                }
            }
        }
        Ok(None)
    }

    fn reach(&self, st: &State, id: &str) -> Reach {
        let files = files_of(st, self.r, id);
        if self.is_whole(&members(st, id), &files) {
            return Reach::Whole;
        }
        let Some(pin) = st.unit.get(id).and_then(|e| e.pin.as_deref()) else {
            return Reach::Unknown("it has no pin to compare with".into());
        };
        if files.is_empty() {
            return Reach::Unknown("the scan no longer says which files it had".into());
        }
        match self.seen(pin, &files) {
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
    let project = Project::read(dir, r);
    let ids: BTreeSet<&str> = st.passed_leads().chain(judged).collect();
    let mut all: BTreeMap<String, Reach> = ids
        .iter()
        .map(|id| (id.to_string(), project.reach(st, id)))
        .collect();
    through_whole(st, r, &mut all);
    all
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
        for dep in &u.depends_on {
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

    fn lines(text: &str) -> Vec<String> {
        code_lines(text.as_bytes())
    }

    #[test]
    fn comments_are_no_change_and_includes_are_code() {
        assert_eq!(lines("x = 1\n# wired\n// no\n"), lines("x = 1\n"));
        assert_ne!(lines("#include \"a.h\"\n"), lines(""));
    }

    #[test]
    fn an_import_that_went_away_is_seen() {
        let all = ["p/tokens.py", "p/filters/tokens.py"];
        let top = name_of("p/tokens.py", &all).unwrap();
        let sub = name_of("p/filters/tokens.py", &all).unwrap();
        let was = lines("from p import tokens, keywords\n");
        let kept = lines("from p import keywords, tokens\n");
        let moved = lines("from rs import tokens\nfrom p import keywords\n");
        assert!(!dropped(&was, &kept, &top, "p/lexer.py"));
        assert!(dropped(&was, &moved, &top, "p/lexer.py"));
        assert!(!dropped(&was, &moved, &sub, "p/lexer.py"));
        let one = name_of("p/keywords.py", &all).unwrap();
        assert!(!dropped(&was, &moved, &one, "p/lexer.py"));
        let relative = lines("from .tokens import x\n");
        assert!(dropped(&relative, &[], &sub, "p/filters/a.py"));
        assert!(!dropped(&lines("print('keywords')\n"), &[], &one, "p/a.py"));
    }

    #[test]
    fn a_build_file_says_what_it_links() {
        let before = lines("SRC = a.c b.c\nOBJ = c.o\n");
        let now = lines("SRC = b.c\nOBJ = c.o\nLIBS = libport.a\n");
        assert!(linked(&before, &now, "src/a.c"));
        assert!(!linked(&before, &now, "src/c.c"));
        // `keywords = [...]` of a manifest is not `keywords.py`.
        assert!(!linked(&[], &lines("keywords = []\n"), "p/keywords.py"));
    }
}
