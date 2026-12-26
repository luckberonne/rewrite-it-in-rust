//! What `riir.toml` says is there to judge the port, and is no work to do: the frozen copy of the
//! original when the live one is counted too, the drivers and helpers its commands run, the corpus.
//!
//! Only what the contract names is left out, and the report says each one. When in doubt a file
//! counts: a unit listed for nothing is seen by a person, one that is missing is not.

use super::LeftOut;
use super::driver_imports;
use super::read::FileRec;
use crate::contract::{self, File};
use crate::options::shell_words;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::path::Path;

const COPY: &str =
    "the frozen copy of the original (`[gate] original` in riir.toml): the live one is counted";
const HELPER: &str =
    "a driver or a helper that riir.toml runs: it judges the port, it is not part of it";
const CORPUS: &str = "an input of the cases in riir.toml";

/// What the contract took out of the work, for who reads only `next` and not the scan: a driver
/// or a corpus can be named wrong, and then work is missing from the list.
pub(crate) fn omissions(left_out: &[LeftOut]) -> Option<String> {
    let named: Vec<&str> = left_out
        .iter()
        .filter(|l| [HELPER, CORPUS].contains(&l.reason))
        .map(|l| l.file.as_str())
        .collect();
    (!named.is_empty()).then(|| {
        format!(
            "riir.toml names these to judge the port, so they are not counted as work: {} (`cargo riir scan` says why each)",
            named.join(", ")
        )
    })
}

/// `a/b` for `./a//b/`, `{root}/a/b` or `a\b`: a path from the project's folder. `None` when it is
/// outside, or the folder itself.
fn inside(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let path = path.strip_prefix("{root}/").unwrap_or(&path);
    if path.starts_with('/') {
        return None;
    }
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            _ => parts.push(part),
        }
    }
    (!parts.is_empty()).then(|| parts.join("/"))
}

/// Is `rel` the path `of`, or below it?
fn within(rel: &str, of: &str) -> bool {
    rel.strip_prefix(of)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
}

/// The files of the project that a command names: `python3 tests/drive.py {}`, `-m tests.drive`.
fn named(command: &str, known: &HashSet<&str>) -> Vec<String> {
    let words = shell_words(command);
    let mut out = Vec::new();
    for (i, word) in words.iter().enumerate() {
        let module = i > 0 && words[i - 1] == "-m";
        let tries = if module {
            let path = word.replace('.', "/");
            vec![format!("{path}.py"), format!("{path}/__main__.py")]
        } else {
            vec![word.clone()]
        };
        let found = tries.iter().filter_map(|t| inside(t));
        out.extend(found.filter(|t| known.contains(t.as_str())));
    }
    out
}

/// The files of the project that `command` names, as the folder `dir` has them.
pub(crate) fn named_files(dir: &Path, command: &str) -> Vec<String> {
    let found: Vec<String> = shell_words(command)
        .iter()
        .flat_map(|w| [inside(w), inside(&format!("{}.py", w.replace('.', "/")))])
        .flatten()
        .filter(|p| dir.join(p).is_file())
        .collect();
    found
}

/// The programs among `all` (the files of the project) that the contract's commands run to judge,
/// and what they import from their own folder.
pub(crate) fn helpers(dir: &Path, all: &[String]) -> Vec<String> {
    let Ok(text) = std::fs::read_to_string(dir.join(contract::FILE)) else {
        return Vec::new();
    };
    let Ok(file) = contract::raw(&text) else {
        return Vec::new();
    };
    let known: HashSet<&str> = all.iter().map(String::as_str).collect();
    let d = &file.diff;
    let commands = [
        &d.old,
        &d.new,
        &d.before,
        &d.fuzz.generator,
        &file.gate.original_tests,
    ];
    let mut out: Vec<String> = commands
        .into_iter()
        .flatten()
        .chain(d.cases.iter().filter_map(|c| c.before.as_ref()))
        .flat_map(|c| named(c, &known))
        .collect();
    let imported = driver_imports::reached(dir, &out, &known);
    out.extend(imported);
    out.sort();
    out.dedup();
    out
}

/// The files that the commands of a contract judge the port with: what `old`, `before`, the
/// generator and the original's tests run, what only `new` runs if it is called a driver (else it
/// is the port's own wiring), and what those import from their own folder. Rust sources and
/// manifests are the port, but not the source of a driver that `new` runs built. `read` gives the text of a file. Each comes with whether only the new
/// side runs it: then it is a file of the port's, which nobody should be told to throw away.
pub(crate) fn judge_programs(
    file: &File,
    known: &HashSet<&str>,
    read: &dyn Fn(&str) -> String,
) -> BTreeMap<String, bool> {
    let d = &file.diff;
    let run = |command: &Option<String>| {
        command
            .as_deref()
            .map(|c| named(c, known))
            .unwrap_or_default()
    };
    let mut old = run(&d.old);
    old.extend(run(&d.before));
    old.extend(run(&d.fuzz.generator));
    old.extend(run(&file.gate.original_tests));
    old.extend(d.cases.iter().flat_map(|c| run(&c.before)));
    let mut new = run(&d.new);
    new.retain(|f| is_called_a_driver(f));
    let mut found: BTreeMap<String, bool> = imported(new, known, read)
        .into_iter()
        .map(|f| (f, true))
        .collect();
    found.extend(imported(old, known, read).into_iter().map(|f| (f, false)));
    let built = d.new.as_deref().map(|c| built_drivers(c, known));
    found.extend(built.into_iter().flatten().map(|f| (f, true)));
    found
}

/// The source of what `cargo riir driver rust` prints, when the command runs it built:
/// `drivers/riir_call.rs` with `target/release/riir_call` or `cargo run --bin riir_call`. Only under
/// that name: any other program in Rust is the port, or a test of it.
fn built_drivers(command: &str, known: &HashSet<&str>) -> Vec<String> {
    if !runs_rust_driver(command) {
        return Vec::new();
    }
    let is_one = |rel: &&&str| {
        let path = rel.strip_suffix(".rs").unwrap_or_default();
        let path = path.strip_suffix("/main").unwrap_or(path);
        is_rust_driver(path.rsplit('/').next().unwrap_or(path))
    };
    known
        .iter()
        .filter(is_one)
        .map(|f| (*f).to_string())
        .collect()
}

/// Is it the name of the program that `cargo riir driver rust` is for?
pub(crate) fn is_rust_driver(name: &str) -> bool {
    matches!(name, "riir_call" | "riir-call")
}

pub(crate) fn runs_rust_driver(command: &str) -> bool {
    shell_words(command).iter().any(|w| {
        let name = w.rsplit(['/', '\\', '=']).next().unwrap_or(w);
        is_rust_driver(name.strip_suffix(".exe").unwrap_or(name))
    })
}

/// `left` and what they import from their own folder, without what is Rust's.
fn imported(
    mut left: Vec<String>,
    known: &HashSet<&str>,
    read: &dyn Fn(&str) -> String,
) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    while let Some(next) = left.pop() {
        let port = next.ends_with(".rs")
            || matches!(next.rsplit('/').next(), Some("Cargo.toml" | "Cargo.lock"));
        if !port && found.insert(next.clone()) {
            left.extend(driver_imports::imports_in(&read(&next), &next, known));
        }
    }
    found
}

/// Does the command give the original to what it runs: `python3 tools/drive.py legacy/tool.py {}`?
fn names_the_original(command: &str, original: &str) -> bool {
    shell_words(command)
        .iter()
        .flat_map(|w| [inside(w), inside(&w.replace('.', "/"))])
        .flatten()
        .any(|w| within(&w, original))
}

/// What a file that only drives a program is called.
const DRIVERS: [&str; 11] = [
    "drive", "driver", "drivers", "harness", "parity", "riir", "shim", "test", "testing", "tests",
    "wrapper",
];

pub(crate) fn is_called_a_driver(rel: &str) -> bool {
    rel.to_ascii_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric())
        .any(|word| DRIVERS.contains(&word))
}

struct Roles {
    /// `[gate] original`, as a path from the project's folder.
    original: Option<String>,
    /// Files that are the original although nothing says so: without `[gate] original`, what `old` runs.
    program: Vec<String>,
    helpers: Vec<String>,
    corpus: Vec<String>,
}

impl Roles {
    fn new(file: &File, known: &HashSet<&str>) -> Self {
        let text = |p: &Path| inside(&p.to_string_lossy());
        let d = &file.diff;
        let original = file.gate.original.as_deref().and_then(text);
        let run = |command: &Option<String>| {
            command
                .as_deref()
                .map(|c| named(c, known))
                .unwrap_or_default()
        };
        let (old, new) = (run(&d.old), run(&d.new));
        let mut helpers = run(&d.before);
        helpers.extend(run(&d.fuzz.generator));
        helpers.extend(run(&file.gate.original_tests));
        helpers.extend(d.cases.iter().flat_map(|c| run(&c.before)));
        let program = if let Some(original) = &original {
            // The original is somewhere else, so these only call it. Unless `original` says a part
            // of the program and `old` runs the rest of it: `python3 app.py` with `pkg`.
            let gives = d
                .old
                .as_deref()
                .is_some_and(|c| names_the_original(c, original));
            let is_driver = |rel: &String| gives || is_called_a_driver(rel);
            helpers.extend(new.into_iter().filter(|rel| !old.contains(rel)));
            helpers.extend(old.into_iter().filter(is_driver));
            Vec::new()
        } else {
            old.into_iter().chain(new).collect()
        };
        let files = d
            .cases
            .iter()
            .flat_map(|c| [&c.input, &c.stdin, &c.fixture]);
        let corpus = d
            .inputs
            .iter()
            .chain(files.flatten())
            .chain(&d.fixture)
            .filter_map(|p| text(p))
            .collect();
        Self {
            original,
            program,
            helpers,
            corpus,
        }
    }

    fn is_original(&self, rel: &str) -> bool {
        self.original.as_deref().is_some_and(|o| within(rel, o))
            || self.program.iter().any(|p| p == rel)
    }

    /// A tool can be tried on its own source: that is no corpus to leave out.
    fn holds_the_original(&self, folder: &str) -> bool {
        self.original.as_deref().is_some_and(|o| within(o, folder))
            || self.program.iter().any(|p| within(p, folder))
    }
}

/// Do two files say mostly the same? The live one may have changed since the copy.
fn alike(root: &Path, a: &str, b: &str) -> bool {
    let read = |rel: &str| std::fs::read(root.join(rel)).ok();
    let (Some(a), Some(b)) = (read(a), read(b)) else {
        return false;
    };
    if a == b {
        return true;
    }
    let lines = |bytes: &[u8]| -> HashSet<String> {
        String::from_utf8_lossy(bytes)
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| l.len() > 3)
            .collect()
    };
    let (a, b) = (lines(&a), lines(&b));
    2 * a.intersection(&b).count() >= a.len().max(b.len()).max(1)
}

/// The program the original was copied from, somewhere else in the project.
struct Live {
    /// Where it is: `app` when `legacy/x/y.py` is also `app/x/y.py`.
    folder: String,
    /// Its files, and the ones of the original that they are.
    files: HashSet<String>,
    copied: HashSet<String>,
    /// It has at least half of the original: what is no longer there was ported.
    whole: bool,
}

/// A file with less code than this is the same in many places: an `__init__.py`.
const TRIVIAL: usize = 3;

/// The folder with most of the original at the same paths, by lines of code. Tests say nothing: a
/// port has them as well.
fn live_copy(root: &Path, original: &str, files: &[&FileRec]) -> Option<Live> {
    let (mine, others): (Vec<&FileRec>, Vec<&FileRec>) = files
        .iter()
        .filter(|f| !f.is_test && f.code > 0)
        .partition(|f| within(&f.rel, original));
    let mut found: BTreeMap<&str, Vec<(&FileRec, &str)>> = BTreeMap::new();
    for f in &mine {
        let rest = f.rel[original.len()..].trim_start_matches('/');
        // The original can be one file.
        let rest = if rest.is_empty() {
            f.rel.rsplit('/').next().unwrap_or(&f.rel)
        } else {
            rest
        };
        for o in others.iter().filter(|o| within_end(&o.rel, rest)) {
            if alike(root, &f.rel, &o.rel) {
                let folder = o.rel[..o.rel.len() - rest.len()].trim_end_matches('/');
                found.entry(folder).or_default().push((f, &o.rel));
            }
        }
    }
    let code = |pairs: &[(&FileRec, &str)]| pairs.iter().map(|(f, _)| f.code).sum::<usize>();
    let (folder, mut pairs) = found.into_iter().max_by_key(|(_, pairs)| code(pairs))?;
    let whole = 2 * code(&pairs) >= mine.iter().map(|f| f.code).sum();
    if !whole {
        pairs.retain(|(f, _)| f.code >= TRIVIAL);
    }
    (!pairs.is_empty()).then(|| Live {
        folder: folder.to_string(),
        files: pairs.iter().map(|(_, rel)| (*rel).to_string()).collect(),
        copied: pairs.iter().map(|(f, _)| f.rel.clone()).collect(),
        whole,
    })
}

/// A program can be tried on its own source (`inputs = ["src"]`). Then that folder is no corpus:
/// it is the work to do, and the frozen copy is what is there twice.
fn drop_live_corpora(root: &Path, original: &str, files: &[FileRec], corpus: &mut Vec<String>) {
    let all: Vec<&FileRec> = files.iter().collect();
    let in_corpus = |f: &FileRec| corpus.iter().any(|p| within(&f.rel, p));
    if !files.iter().any(in_corpus) {
        return;
    }
    let outside: Vec<&FileRec> = files
        .iter()
        .filter(|f| within(&f.rel, original) || !in_corpus(f))
        .collect();
    if live_copy(root, original, &outside).is_some_and(|l| l.whole) {
        return;
    }
    let Some(live) = live_copy(root, original, &all).filter(|l| l.whole) else {
        return;
    };
    corpus.retain(|p| {
        let around = live.folder.is_empty() || within(p, &live.folder);
        let here = files.iter().filter(|f| !f.is_test && within(&f.rel, p));
        let (of_it, code) = here.fold((0, 0), |(of_it, code), f| {
            let mine = if live.files.contains(&f.rel) {
                f.code
            } else {
                0
            };
            (of_it + mine, code + f.code)
        });
        // Samples with a copy of the program among them are still samples.
        !(around && of_it > 0 && 2 * of_it >= code)
    });
}

/// Does the path end with these components?
fn within_end(rel: &str, end: &str) -> bool {
    rel.strip_suffix(end)
        .is_some_and(|rest| rest.is_empty() || rest.ends_with('/'))
}

/// Take what only judges the port out of `files`, and say so.
pub(super) fn leave_out(root: &Path, files: &mut Vec<FileRec>, left_out: &mut Vec<LeftOut>) {
    let Ok(text) = std::fs::read_to_string(root.join(contract::FILE)) else {
        return;
    };
    // `diff` says what is wrong with a contract that cannot be read.
    let Ok(contract) = contract::raw(&text) else {
        return;
    };
    let known: HashSet<&str> = files.iter().map(|f| f.rel.as_str()).collect();
    let mut roles = Roles::new(&contract, &known);
    if let Some(original) = &roles.original {
        drop_live_corpora(root, original, files, &mut roles.corpus);
    }
    {
        let known: HashSet<&str> = files.iter().map(|f| f.rel.as_str()).collect();
        let theirs = driver_imports::only_theirs(root, &roles.helpers, &known);
        roles.helpers.extend(theirs);
    }
    let mut why: BTreeMap<String, &'static str> = BTreeMap::new();
    for f in files.iter().filter(|f| !roles.is_original(&f.rel)) {
        let of = |list: &[String]| {
            list.iter()
                .any(|p| within(&f.rel, p) && !roles.holds_the_original(p))
        };
        if of(&roles.corpus) {
            why.insert(f.rel.clone(), CORPUS);
        } else if of(&roles.helpers) {
            why.insert(f.rel.clone(), HELPER);
        }
    }
    if let Some(original) = &roles.original {
        let rest: Vec<FileRec>;
        (rest, *files) = std::mem::take(files)
            .into_iter()
            .partition(|f| why.contains_key(&f.rel));
        // Its tests go with it when all of it does.
        let copied: HashSet<String> =
            match live_copy(root, original, &files.iter().collect::<Vec<_>>()) {
                Some(l) if l.whole => files
                    .iter()
                    .filter(|f| within(&f.rel, original))
                    .map(|f| f.rel.clone())
                    .collect(),
                Some(l) => l.copied,
                None => HashSet::new(),
            };
        // The entry point of the live program is what both commands may run: `NEW=1 python3 app.py`.
        let live = |rel: &str| {
            files.iter().any(|f| {
                within(&f.rel, original)
                    && within_end(rel, f.rel[original.len()..].trim_start_matches('/'))
                    && alike(root, &f.rel, rel)
            })
        };
        let back: Vec<String> = rest
            .iter()
            .filter(|f| why.get(&f.rel) == Some(&HELPER) && live(&f.rel))
            .map(|f| f.rel.clone())
            .collect();
        for rel in back {
            why.remove(&rel);
        }
        files.extend(rest);
        files.sort_by(|a, b| a.rel.cmp(&b.rel));
        let code = files
            .iter()
            .filter(|f| copied.contains(&f.rel))
            .map(|f| f.code)
            .sum();
        if !copied.is_empty() {
            left_out.push(LeftOut {
                file: original.clone(),
                code,
                reason: COPY,
            });
            files.retain(|f| !copied.contains(&f.rel));
        }
    }
    // A corpus can have thousands of files: one line for each folder of it.
    let mut corpus: BTreeMap<String, usize> = BTreeMap::new();
    for f in files.iter() {
        match why.get(&f.rel) {
            Some(&CORPUS) => {
                let folder = roles.corpus.iter().find(|p| within(&f.rel, p));
                *corpus.entry(folder.unwrap_or(&f.rel).clone()).or_default() += f.code;
            }
            Some(&reason) => left_out.push(LeftOut {
                file: f.rel.clone(),
                code: f.code,
                reason,
            }),
            None => {}
        }
    }
    left_out.extend(corpus.into_iter().map(|(file, code)| LeftOut {
        file,
        code,
        reason: CORPUS,
    }));
    files.retain(|f| !why.contains_key(&f.rel));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn paths_from_the_project() {
        assert_eq!(inside("./a//b/").as_deref(), Some("a/b"));
        assert_eq!(inside("{root}/a/../b").as_deref(), Some("b"));
        for outside in ["/a", "../a", ".", "a/.."] {
            assert_eq!(inside(outside), None, "{outside}");
        }
    }

    #[test]
    fn a_driver_is_given_the_original_or_is_called_one() {
        for (command, is) in [
            ("python3 tools/run.py legacy/tool.py {}", true),
            ("python3 tools/run.py {root}/legacy {}", true),
            ("python3 -m legacy.tool {}", true),
            ("python3 legacy2/app.py {}", false),
        ] {
            assert_eq!(names_the_original(command, "legacy"), is, "{command}");
        }
        assert!(is_called_a_driver("tools/drive_old.py"));
        assert!(!is_called_a_driver("app/latest.py"));
    }

    #[test]
    fn a_driver_in_rust_is_no_part_of_the_port() {
        let known = HashSet::from([
            "drivers/riir_call.rs",
            "drivers/other.rs",
            "tests/harness/main.rs",
            "src/bin/driver.rs",
            "src/riir_call.py",
        ]);
        for (command, found) in [
            ("target/release/riir_call", "drivers/riir_call.rs"),
            (
                "target/release/riir_call.exe slugify",
                "drivers/riir_call.rs",
            ),
            ("cargo run -q --bin=riir_call --", "drivers/riir_call.rs"),
            ("target/debug/harness {}", ""),
            ("target/release/driver {}", ""),
            ("target/release/tool {}", ""),
        ] {
            assert_eq!(built_drivers(command, &known).join(" "), found, "{command}");
        }
    }

    #[test]
    fn a_command_names_files_and_modules() {
        let known = HashSet::from(["t/drive.py", "tool/__main__.py", "x.py"]);
        assert_eq!(
            named("env A=1 python3 ./t/drive.py {} --x x", &known),
            ["t/drive.py"]
        );
        assert_eq!(named("python3 -m tool {}", &known), ["tool/__main__.py"]);
        assert!(named("./target/release/tool {}", &known).is_empty());
    }
}
