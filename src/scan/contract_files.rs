//! What `riir.toml` says is there to judge the port, and is no work to do: the frozen copy of the
//! original when the live one is counted too, the drivers and helpers its commands run, the corpus.
//!
//! Only what the contract names is left out, and the report says each one. When in doubt a file
//! counts: a unit listed for nothing is seen by a person, one that is missing is not.

use super::LeftOut;
use super::read::FileRec;
use crate::contract::{self, File};
use crate::options::shell_words;
use std::collections::{BTreeMap, HashSet};
use std::path::Path;

const COPY: &str =
    "the frozen copy of the original (`[gate] original` in riir.toml): the live one is counted";
const HELPER: &str =
    "a driver or a helper that riir.toml runs: it judges the port, it is not part of it";
const CORPUS: &str = "an input of the cases in riir.toml";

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
        let program = if original.is_some() {
            // The original is somewhere else, so these only call it.
            helpers.extend(old.into_iter().chain(new));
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

/// Files of the original's folder that are also somewhere else in the project, at the same path from
/// some folder. All of them, when that folder has at least half: what is no longer there was ported.
fn copies(root: &Path, original: &str, files: &[FileRec]) -> HashSet<String> {
    let (mine, others): (Vec<&FileRec>, Vec<&FileRec>) =
        files.iter().partition(|f| within(&f.rel, original));
    let from_folder = |rel: &str| {
        let rest = rel[original.len()..].trim_start_matches('/');
        // The original can be one file.
        let rest = if rest.is_empty() {
            rel.rsplit('/').next().unwrap_or(rel)
        } else {
            rest
        };
        rest.to_string()
    };
    let mut live: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    for f in mine.iter().filter(|f| !f.is_test) {
        let rest = from_folder(&f.rel);
        for o in others.iter().filter(|o| within_end(&o.rel, &rest)) {
            if alike(root, &f.rel, &o.rel) {
                let folder = &o.rel[..o.rel.len() - rest.len()];
                live.entry(folder).or_default().push(&f.rel);
            }
        }
    }
    let program = mine.iter().filter(|f| !f.is_test).count();
    let Some(best) = live.values().max_by_key(|found| found.len()) else {
        return HashSet::new();
    };
    if 2 * best.len() >= program {
        mine.iter().map(|f| f.rel.clone()).collect()
    } else {
        best.iter().map(|rel| (*rel).to_string()).collect()
    }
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
    let roles = Roles::new(&contract, &known);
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
        let copied = copies(root, original, files);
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
