//! Requirements files, and the files they pull in: `-r base.txt` is where many projects keep
//! their real dependencies.

use super::DepHit;
use super::python::python;
use crate::graph::dir_of;
use regex::Regex;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

static REQ_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([A-Za-z0-9][A-Za-z0-9._-]*)").unwrap());
/// `name @ https://…`: a PEP 508 direct reference still names its package.
static REQ_DIRECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*([A-Za-z0-9][A-Za-z0-9._-]*)\s*(?:\[[^\]]*\])?\s*@").unwrap()
});
static REQ_EGG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[#&]egg=([A-Za-z0-9][A-Za-z0-9._-]*)").unwrap());
/// A package and its version, as opposed to a line of prose.
static REQ_SHAPE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\w[\w.-]*\s*(\[[^\]]*\])?\s*($|[;#@=<>!~\\(])").unwrap());

/// Bigger than any list written by hand; also what keeps a stray `-r data.bin` harmless.
const MAX_BYTES: u64 = 1_500_000;

/// The package a requirement line names. A URL, VCS link or local path names none, unless it
/// says so (`name @ git+https://…`, `…#egg=name`): reading `git+https://…` as a package `git`
/// would invent a dependency.
pub(super) fn requirement_name(line: &str) -> Option<String> {
    let line = line.trim();
    let located = line.contains("://")
        || line.starts_with(['.', '/', '~', '\\'])
        || line.starts_with("file:")
        || line.ends_with(".whl")
        || line.ends_with(".tar.gz")
        || line.ends_with(".zip");
    if located {
        REQ_DIRECT
            .captures(line)
            .or_else(|| REQ_EGG.captures(line))
            .map(|c| c[1].to_string())
    } else {
        REQ_LINE.captures(line).map(|c| c[1].to_string())
    }
}

/// requirements-dev.txt, requirements/test.txt, docs/requirements.txt…
pub(super) fn is_dev_requirements(rel: &str) -> bool {
    // Whole words only: "services/pricing" is not CI.
    words(rel).any(|w| {
        matches!(
            w.as_str(),
            "dev"
                | "develop"
                | "development"
                | "test"
                | "tests"
                | "testing"
                | "doc"
                | "docs"
                | "lint"
                | "linting"
                | "ci"
                | "typing"
                | "bench"
        )
    })
}

fn words(rel: &str) -> impl Iterator<Item = String> {
    rel.split(['/', '-', '_', '.']).map(str::to_ascii_lowercase)
}

/// `requirements.txt`, `requirements-prod.txt`, `requirements/base.txt`: installed on their own,
/// even when a development file also includes them.
fn is_runtime_name(rel: &str) -> bool {
    let file = rel.rsplit('/').next().unwrap_or(rel);
    file == "requirements.txt"
        || words(file).any(|w| {
            matches!(
                w.as_str(),
                "base" | "common" | "core" | "main" | "prod" | "production" | "runtime"
            )
        })
}

/// `requirements*.txt` anywhere, or any `.txt` in a `requirements/` folder.
pub(super) fn is_requirements_file(rel: &str) -> bool {
    let (dir, file) = rel.rsplit_once('/').unwrap_or(("", rel));
    file.ends_with(".txt") && (file.starts_with("requirements") || in_requirements_dir(dir))
}

fn in_requirements_dir(dir: &str) -> bool {
    matches!(dir.rsplit('/').next(), Some("requirements" | "reqs"))
}

/// A file written by `pip-compile` or `uv pip compile` pins the whole tree. Keep only
/// the entries it says came from the input file rather than from another package.
fn direct_requirements(content: &str) -> String {
    let compiled = content
        .lines()
        .take(5)
        .any(|l| l.starts_with('#') && (l.contains("pip-compile") || l.contains("pip compile")));
    // Without `# via` notes there is no telling them apart.
    if !compiled || !content.contains("# via") {
        return content.to_string();
    }
    let mut out = String::new();
    let mut requirement = "";
    let mut in_via = false;
    let mut direct = false;
    for line in content.lines().chain(["end"]) {
        let trimmed = line.trim();
        if let Some(comment) = trimmed.strip_prefix('#') {
            let comment = comment.trim();
            let reason = comment.strip_prefix("via").map(str::trim);
            in_via |= reason.is_some();
            let reason = reason.unwrap_or(comment);
            direct |= in_via
                && (reason.starts_with("-r ")
                    || ["(pyproject.toml)", "(setup.py)", "(setup.cfg)"]
                        .iter()
                        .any(|input| reason.contains(input)));
        } else if !trimmed.starts_with("--") && !trimmed.is_empty() {
            if direct {
                out.push_str(requirement);
                out.push('\n');
            }
            requirement = line;
            in_via = false;
            direct = false;
        }
    }
    out
}

/// Blank, a comment, an option, a location or a package: anything but prose.
fn is_requirement_line(line: &str) -> bool {
    let option = line
        .strip_prefix('-')
        .is_some_and(|rest| rest.starts_with(|c: char| c == '-' || c.is_ascii_alphabetic()));
    line.is_empty()
        || line.starts_with(['#', '.', '/'])
        || option
        || line
            .split_whitespace()
            .next()
            .is_some_and(|w| w.contains("://"))
        || REQ_SHAPE.is_match(line)
}

/// The value of an option pip accepts as `-r x`, `-rx`, `--requirement x` or `--requirement=x`.
fn option<'a>(line: &'a str, short: &str, long: &str) -> Option<&'a str> {
    let line = line.split(" #").next().unwrap_or(line);
    let value = match line.strip_prefix(long) {
        Some(rest) if rest.starts_with([' ', '\t', '=']) => rest,
        _ => line.strip_prefix(short)?,
    };
    let value = value
        .trim_start_matches([' ', '\t', '='])
        .trim()
        .trim_matches(['"', '\'']);
    (!value.is_empty()).then_some(value)
}

/// Where `spec` leads from `dir`, as a path below the project. `None` for URLs, absolute paths
/// and anything that climbs out of it.
fn resolve_inside(dir: &str, spec: &str) -> Option<String> {
    let spec = spec.replace('\\', "/");
    if spec.starts_with(['/', '~']) || spec.contains(':') {
        return None;
    }
    let mut parts: Vec<&str> = dir.split('/').filter(|s| !s.is_empty()).collect();
    for segment in spec.split('/') {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

/// Read an included file, unless it is missing, huge or a link that leaves the project.
fn read_inside(root: &Path, rel: &str) -> Option<String> {
    let path = root.join(rel).canonicalize().ok()?;
    let meta = path.metadata().ok()?;
    if !path.starts_with(root) || !meta.is_file() || meta.len() > MAX_BYTES {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let text = String::from_utf8_lossy(&bytes);
    Some(text.trim_start_matches('\u{feff}').to_string())
}

/// What one file says.
struct Parsed {
    packages: Vec<String>,
    /// Files it installs with `-r`.
    includes: Vec<String>,
    /// Files it only takes versions from with `-c`.
    constraints: Vec<String>,
}

impl Parsed {
    fn new(rel: &str, content: &str) -> Parsed {
        let targets = |short: &str, long: &str| -> Vec<String> {
            content
                .lines()
                .filter_map(|l| option(l.trim(), short, long))
                .filter_map(|spec| resolve_inside(dir_of(rel), spec))
                .filter(|target| target != rel)
                .collect()
        };
        Parsed {
            packages: package_names(content),
            includes: targets("-r", "--requirement"),
            constraints: targets("-c", "--constraint"),
        }
    }
}

fn package_names(content: &str) -> Vec<String> {
    direct_requirements(content)
        .lines()
        .map(str::trim)
        .filter_map(|line| {
            // `-e git+https://…#egg=name` is a dependency; `-e .` is the project itself.
            let editable = option(line, "-e", "--editable").filter(|l| l.contains("://"));
            let line = editable.unwrap_or(line);
            (!line.starts_with(['#', '-'])).then(|| requirement_name(line))?
        })
        .collect()
}

/// The packages of one file on its own.
pub(super) fn parse(rel: &str, content: &str) -> Vec<DepHit> {
    hits(rel, &package_names(content), is_dev_requirements(rel))
}

fn hits(rel: &str, packages: &[String], dev: bool) -> Vec<DepHit> {
    packages.iter().map(|name| python(name, rel, dev)).collect()
}

/// The requirements files of a project, read together: what a package is for depends on which
/// file asks for it.
#[derive(Default)]
pub struct Requirements {
    /// Path, contents and whether the folder it is in is only for tooling.
    found: BTreeMap<String, (Parsed, bool)>,
    /// Files another manifest names, and whether it does so for development only.
    declared: Vec<(String, bool)>,
}

impl Requirements {
    /// A file found while walking the project.
    pub fn add(&mut self, rel: &str, content: &str, tooling: bool) {
        // `requirements/` may also hold what the product has to do, in prose.
        let named = rel
            .rsplit('/')
            .next()
            .is_some_and(|f| f.starts_with("requirements"));
        let is_list = || content.lines().map(str::trim).all(is_requirement_line);
        if named || is_list() {
            self.found
                .insert(rel.to_string(), (Parsed::new(rel, content), tooling));
        }
    }

    /// A file that `pyproject.toml` or `setup.cfg` reads its dependencies from.
    pub fn declare(&mut self, rel: String, dev: bool) {
        self.declared.push((rel, dev));
    }

    /// Follow every include. A file reached from a runtime file is runtime; one that only
    /// development files reach is for development.
    pub fn resolve(self, root: &Path) -> Vec<DepHit> {
        let Requirements { found, declared } = self;
        let mentioned = |of: fn(&Parsed) -> &Vec<String>| -> HashSet<String> {
            found.values().flat_map(|(p, _)| of(p)).cloned().collect()
        };
        let included = mentioned(|p| &p.includes);
        let constraints = mentioned(|p| &p.constraints);
        let claimed: HashSet<&str> = declared.iter().map(|(rel, _)| rel.as_str()).collect();

        // Files that speak for themselves, by their name.
        let mut alone: Vec<(String, bool)> = Vec::new();
        let mut leftover: Vec<(String, bool)> = Vec::new();
        for (rel, (_, tooling)) in &found {
            let file = rel.rsplit('/').next().unwrap_or(rel);
            let pins = file.contains("constraint") || constraints.contains(rel);
            if claimed.contains(rel.as_str()) || (pins && !included.contains(rel)) {
                continue;
            }
            let start = (rel.clone(), *tooling || is_dev_requirements(rel));
            if included.contains(rel) && !is_runtime_name(rel) {
                leftover.push(start);
            } else {
                alone.push(start);
            }
        }

        let mut walk = Walk {
            root,
            files: found.into_iter().map(|(k, (p, _))| (k, Some(p))).collect(),
            seen: HashSet::new(),
            out: Vec::new(),
        };
        walk.follow(declared);
        walk.follow(alone);
        // Files that only include each other: nobody else spoke for them.
        leftover.retain(|(rel, _)| !walk.reached(rel));
        walk.follow(leftover);
        walk.out
    }
}

struct Walk<'a> {
    root: &'a Path,
    /// Files read so far; `None` for those that cannot be.
    files: HashMap<String, Option<Parsed>>,
    /// (file, dev) pairs already counted: what stops a cycle.
    seen: HashSet<(String, bool)>,
    out: Vec<DepHit>,
}

impl Walk<'_> {
    fn reached(&self, rel: &str) -> bool {
        [false, true]
            .iter()
            .any(|&dev| self.seen.contains(&(rel.to_string(), dev)))
    }

    fn follow(&mut self, mut queue: Vec<(String, bool)>) {
        while let Some((rel, dev)) = queue.pop() {
            if !self.seen.insert((rel.clone(), dev)) {
                continue;
            }
            if !self.files.contains_key(&rel) {
                let parsed = read_inside(self.root, &rel).map(|text| Parsed::new(&rel, &text));
                self.files.insert(rel.clone(), parsed);
            }
            let Some(Some(file)) = self.files.get(&rel) else {
                continue;
            };
            self.out.extend(hits(&rel, &file.packages, dev));
            queue.extend(
                file.includes
                    .iter()
                    .map(|target| (target.clone(), dev || is_dev_requirements(target))),
            );
        }
    }
}
