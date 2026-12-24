//! Which module a row of the profile belongs to, and what is left over.

use super::parse::{Entry, Profile, Unit};
use crate::scan::Unit as Module;
use serde::Serialize;
use std::collections::{BTreeMap, HashMap};

/// Time that this plan cannot put on a module. It is shown: dropping it would inflate every share.
const NO_FILE: &str = "the frame names no source file";
const NOT_PLANNED: &str =
    "its file is no module of this plan: libraries, tests, generated or ignored code";
const AMBIGUOUS: &str = "its path matches files of several modules";

#[derive(Debug, Clone, Serialize)]
pub struct ModuleTime {
    pub id: String,
    pub weight: f64,
    /// Of the whole profile.
    pub share: f64,
    /// The most the whole program could speed up if this module took no time at all:
    /// 1 / (1 − share). `None` when the profile holds nothing else.
    pub ceiling: Option<f64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Unattributed {
    pub why: &'static str,
    pub weight: f64,
    pub share: f64,
    /// The biggest files or frames behind it.
    pub examples: Vec<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProfileReport {
    pub file: String,
    pub unit: Unit,
    /// Everything read from the profile: modules, plus what is not attributed.
    pub total: f64,
    pub modules: Vec<ModuleTime>,
    pub unattributed: Vec<Unattributed>,
    /// Lines that could not be read; their time is not in `total`.
    pub unreadable_lines: usize,
}

impl ProfileReport {
    /// Share of the time that is in modules of the plan.
    pub fn attributed_share(&self) -> f64 {
        self.modules.iter().map(|m| m.share).sum()
    }
}

/// `1 / (1 − share)`, or `None` for a share of everything.
pub fn ceiling(share: f64) -> Option<f64> {
    let rest = 1.0 - share;
    (rest > 1e-9).then_some(1.0 / rest)
}

enum Found {
    Module(usize),
    Several,
    Nothing,
}

/// The files of the plan, found by their name.
struct Files<'a> {
    by_name: HashMap<&'a str, Vec<(&'a str, usize)>>,
}

fn clean(path: &str) -> String {
    let path = path.replace('\\', "/");
    let path = path.strip_prefix("file://").unwrap_or(&path);
    path.trim_start_matches("./").to_string()
}

/// `a.py:12:3` is `a.py`.
fn without_position(token: &str) -> &str {
    let mut t = token;
    while let Some((head, tail)) = t.rsplit_once(':') {
        if tail.is_empty() || !tail.bytes().all(|b| b.is_ascii_digit()) {
            break;
        }
        t = head;
    }
    t
}

impl<'a> Files<'a> {
    fn new(modules: &'a [Module]) -> Self {
        let mut by_name: HashMap<&str, Vec<(&str, usize)>> = HashMap::new();
        for (i, m) in modules.iter().enumerate() {
            for f in &m.files {
                let name = f.rsplit('/').next().unwrap_or(f);
                by_name.entry(name).or_default().push((f, i));
            }
        }
        Self { by_name }
    }

    /// The module whose file the path points at: the profile may write it absolute, or shorter.
    fn find(&self, path: &str) -> Found {
        let path = clean(path);
        let name = path.rsplit('/').next().unwrap_or(&path);
        let mut best: (usize, Vec<usize>) = (0, Vec::new());
        for &(file, module) in self.by_name.get(name).into_iter().flatten() {
            let overlap = if path == file || path.ends_with(&format!("/{file}")) {
                file.len()
            } else if file.ends_with(&format!("/{path}")) {
                path.len()
            } else {
                continue;
            };
            match overlap.cmp(&best.0) {
                std::cmp::Ordering::Greater => best = (overlap, vec![module]),
                std::cmp::Ordering::Equal => best.1.push(module),
                std::cmp::Ordering::Less => {}
            }
        }
        best.1.sort_unstable();
        best.1.dedup();
        match best.1.as_slice() {
            [] => Found::Nothing,
            [one] => Found::Module(*one),
            _ => Found::Several,
        }
    }

    /// Looks at every word of a frame such as `run (src/b.py:7)` for a file of the plan.
    fn in_frame(&self, frame: &str) -> (Found, Option<String>) {
        // `run (my dir/b.py:7)`: what is inside the last parentheses is the path, spaces and all.
        let inside = frame
            .trim_end()
            .strip_suffix(')')
            .and_then(|f| f.rsplit_once('(').map(|(_, path)| without_position(path)));
        let mut seen = None;
        if let Some(path) = inside.filter(|p| p.contains('.')) {
            seen = Some(path.to_string());
            match self.find(path) {
                Found::Nothing => {}
                found => return (found, seen),
            }
        }
        for token in frame.split(|c: char| c.is_whitespace() || "()[]<>\"',".contains(c)) {
            let token = without_position(token);
            if !token.contains('.') {
                continue;
            }
            seen.get_or_insert_with(|| token.to_string());
            match self.find(token) {
                Found::Nothing => {}
                found => return (found, Some(token.to_string())),
            }
        }
        (Found::Nothing, seen)
    }

    fn of(&self, e: &Entry) -> (Found, Option<String>) {
        match &e.file {
            Some(file) => (self.find(file), Some(file.clone())),
            None => self.in_frame(&e.frame),
        }
    }
}

/// The few biggest names behind a pile of unattributed time.
fn top(by_name: BTreeMap<String, f64>) -> Vec<String> {
    let mut all: Vec<(String, f64)> = by_name.into_iter().collect();
    all.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    all.into_iter().take(3).map(|(n, _)| n).collect()
}

pub fn attribute(profile: &Profile, modules: &[Module], file: &str) -> ProfileReport {
    let files = Files::new(modules);
    let total: f64 = profile.entries.iter().map(|e| e.weight).sum();
    let mut per_module = vec![0.0; modules.len()];
    // reason → (weight, names behind it)
    let mut lost: BTreeMap<&'static str, (f64, BTreeMap<String, f64>)> = BTreeMap::new();
    for e in &profile.entries {
        let (why, name) = match files.of(e) {
            (Found::Module(m), _) => {
                per_module[m] += e.weight;
                continue;
            }
            (Found::Several, n) => (AMBIGUOUS, n),
            (Found::Nothing, Some(n)) => (NOT_PLANNED, Some(n)),
            (Found::Nothing, None) => (NO_FILE, None),
        };
        let slot = lost.entry(why).or_default();
        slot.0 += e.weight;
        *slot
            .1
            .entry(name.unwrap_or_else(|| e.frame.clone()))
            .or_default() += e.weight;
    }
    let share = |w: f64| if total > 0.0 { w / total } else { 0.0 };
    let mut modules: Vec<ModuleTime> = modules
        .iter()
        .zip(per_module)
        .filter(|(_, w)| *w > 0.0)
        .map(|(m, weight)| ModuleTime {
            id: m.id.clone(),
            weight,
            share: share(weight),
            ceiling: ceiling(share(weight)),
        })
        .collect();
    modules.sort_by(|a, b| b.weight.total_cmp(&a.weight).then_with(|| a.id.cmp(&b.id)));
    let mut unattributed: Vec<Unattributed> = lost
        .into_iter()
        .map(|(why, (weight, names))| Unattributed {
            why,
            weight,
            share: share(weight),
            examples: top(names),
        })
        .collect();
    unattributed.sort_by(|a, b| b.weight.total_cmp(&a.weight));
    ProfileReport {
        file: file.to_string(),
        unit: profile.unit,
        total,
        modules,
        unattributed,
        unreadable_lines: profile.unreadable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::profile::parse::parse;

    fn module(id: &str, files: &[&str]) -> Module {
        Module {
            id: id.to_string(),
            language: "Python".to_string(),
            files: files.iter().map(ToString::to_string).collect(),
            code: 10,
            depends_on: Vec::new(),
            used_by: 0,
            wave: 0,
            tangled: false,
            score: 0,
            reasons: Vec::new(),
            types_from: Vec::new(),
            vendored: Vec::new(),
            unresolved: Vec::new(),
            certain: true,
        }
    }

    fn units() -> Vec<Module> {
        vec![
            module("src/a", &["src/a.py"]),
            module("src/b", &["src/b.py"]),
            module("x/util", &["x/util.py"]),
            module("y/util", &["y/util.py"]),
        ]
    }

    #[test]
    fn absolute_and_short_paths_find_their_module() {
        let p = parse("file,function,seconds\n/home/u/proj/src/a.py,f,3\nb.py,g,1\nsrc/b.py,g,1\n")
            .unwrap();
        let r = attribute(&p, &units(), "p.csv");
        assert_eq!(r.modules[0].id, "src/a");
        assert_eq!(r.modules[0].weight, 3.0);
        assert_eq!(r.modules[1].weight, 2.0);
        assert!(r.unattributed.is_empty());
    }

    /// py-spy `--full-filenames` writes `slow (/w/my pkg/c.py:3)`: the space is in the path.
    #[test]
    fn a_path_with_spaces_in_a_frame_is_one_path() {
        let mut modules = units();
        modules.push(module("my pkg/c", &["my pkg/c.py"]));
        let text = "<module> (/w/main.py:7);slow (/w/my pkg/c.py:3) 5\nf (src/a.py:1) 2\n";
        let r = attribute(&parse(text).unwrap(), &modules, "p.txt");
        let by = |id: &str| r.modules.iter().find(|m| m.id == id).map(|m| m.weight);
        assert_eq!(by("my pkg/c"), Some(5.0));
        assert_eq!(by("src/a"), Some(2.0));
        assert!(r.unattributed.is_empty());
    }

    #[test]
    fn nothing_is_dropped() {
        let text =
            "main (src/a.py:1) 50\nmain (/usr/lib/python3/json.py:9) 20\nmalloc 10\nutil.py 5\n";
        let r = attribute(&parse(text).unwrap(), &units(), "p.txt");
        let lost: f64 = r.unattributed.iter().map(|u| u.weight).sum();
        let kept: f64 = r.modules.iter().map(|m| m.weight).sum();
        assert_eq!(kept + lost, r.total);
        assert_eq!(r.total, 85.0);
        let why: Vec<_> = r.unattributed.iter().map(|u| u.why).collect();
        assert!(why.contains(&NO_FILE) && why.contains(&NOT_PLANNED) && why.contains(&AMBIGUOUS));
    }

    #[test]
    fn ceiling_is_amdahl() {
        assert_eq!(ceiling(0.5), Some(2.0));
        assert_eq!(ceiling(0.0), Some(1.0));
        assert_eq!(ceiling(1.0), None);
        let p = parse("src/a.py,f,3\nlib.py,g,1\n").unwrap();
        let r = attribute(&p, &units(), "p.csv");
        assert_eq!(r.modules[0].ceiling, Some(4.0));
    }
}
