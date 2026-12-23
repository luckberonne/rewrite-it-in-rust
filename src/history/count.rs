//! Counting commits: per file, and per pair of files that no import joins.

use super::{HistoryReport, Log};
use crate::scan::Unit;
use crate::status::utc;
use crate::ui::thousands;
use serde::Serialize;
use std::collections::{HashMap, HashSet};

/// A commit that touches more files than this tells nothing about what changes together.
const BULK: usize = 50;
/// A pair seen in fewer commits than this may be chance.
const MIN_TOGETHER: usize = 3;
/// Of the commits that touch the rarer file of a pair, at least this share touches the other too.
const MIN_SHARE: f64 = 0.5;
const SHOWN: usize = 10;

#[derive(Debug, Clone, Serialize)]
pub struct Hot {
    pub file: String,
    pub module: String,
    pub commits: usize,
}

#[derive(Debug, Clone, Serialize)]
pub struct Together {
    pub a: String,
    pub b: String,
    pub module_a: String,
    pub module_b: String,
    /// Commits that touched both.
    pub commits: usize,
    pub commits_a: usize,
    pub commits_b: usize,
}

/// The modules each file belongs to, and which pairs of modules import one another.
struct Graph<'a> {
    unit_of: HashMap<&'a str, usize>,
    linked: HashSet<(usize, usize)>,
    units: &'a [Unit],
}

impl<'a> Graph<'a> {
    fn new(units: &'a [Unit]) -> Self {
        let index: HashMap<&str, usize> = units
            .iter()
            .enumerate()
            .map(|(i, u)| (u.id.as_str(), i))
            .collect();
        let mut linked = HashSet::new();
        for (i, u) in units.iter().enumerate() {
            for d in u.depends_on.iter().chain(&u.types_from) {
                if let Some(&j) = index.get(d.as_str()) {
                    linked.insert((i, j));
                    linked.insert((j, i));
                }
            }
        }
        let unit_of = units
            .iter()
            .enumerate()
            .flat_map(|(i, u)| u.files.iter().map(move |f| (f.as_str(), i)))
            .collect();
        Self {
            unit_of,
            linked,
            units,
        }
    }

    fn module(&self, file: &str) -> &str {
        self.unit_of
            .get(file)
            .map_or("", |&i| self.units[i].id.as_str())
    }
}

fn day(secs: u64) -> String {
    utc(secs).chars().take(10).collect()
}

fn limits(log: &Log) -> Vec<String> {
    let mut out = Vec::new();
    if log.shallow {
        out.push(
            "this is a shallow clone: git only has the newest commits here (`git fetch --unshallow`, or `fetch-depth: 0` in GitHub Actions, brings the rest)"
                .to_string(),
        );
    }
    if log.capped {
        out.push(format!(
            "only the newest {} commits were read",
            thousands(log.max_commits)
        ));
    }
    if log.timed_out {
        out.push(format!(
            "reading stopped after {} seconds, with the older commits unread",
            log.max_time.as_secs()
        ));
    }
    out
}

/// Counts over the files the scan put in a module. Files that were deleted or renamed since are
/// not in any module, so their commits count for nothing.
pub fn analyze(log: &Log, units: &[Unit]) -> HistoryReport {
    let graph = Graph::new(units);
    let mut files: Vec<&str> = Vec::new();
    let mut number: HashMap<&str, u32> = HashMap::new();
    let mut commits_of: Vec<usize> = Vec::new();
    let mut pairs: HashMap<(u32, u32), usize> = HashMap::new();
    let mut bulk = 0;
    let mut counted = 0;
    for c in &log.commits {
        if c.files.len() > BULK {
            bulk += 1;
            continue;
        }
        counted += 1;
        let mut ids: Vec<u32> = Vec::new();
        for f in c
            .files
            .iter()
            .filter(|f| graph.unit_of.contains_key(f.as_str()))
        {
            let id = *number.entry(f.as_str()).or_insert_with(|| {
                files.push(f.as_str());
                commits_of.push(0);
                u32::try_from(files.len() - 1).unwrap_or(u32::MAX)
            });
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        for (k, &a) in ids.iter().enumerate() {
            commits_of[a as usize] += 1;
            for &b in &ids[k + 1..] {
                *pairs.entry((a.min(b), a.max(b))).or_insert(0) += 1;
            }
        }
    }
    let mut hot: Vec<Hot> = files
        .iter()
        .zip(&commits_of)
        .filter(|(_, n)| **n >= 2)
        .map(|(f, &n)| Hot {
            file: (*f).to_string(),
            module: graph.module(f).to_string(),
            commits: n,
        })
        .collect();
    hot.sort_by(|a, b| b.commits.cmp(&a.commits).then_with(|| a.file.cmp(&b.file)));
    hot.truncate(SHOWN);
    let mut together: Vec<Together> = pairs
        .iter()
        .filter(|(_, n)| **n >= MIN_TOGETHER)
        .filter_map(|(&(a, b), &n)| {
            let (fa, fb) = (files[a as usize], files[b as usize]);
            let (ua, ub) = (graph.unit_of[fa], graph.unit_of[fb]);
            let rarer = commits_of[a as usize].min(commits_of[b as usize]);
            let joined = ua == ub || graph.linked.contains(&(ua, ub));
            (!joined && n as f64 >= MIN_SHARE * rarer as f64).then(|| Together {
                a: fa.to_string(),
                b: fb.to_string(),
                module_a: graph.module(fa).to_string(),
                module_b: graph.module(fb).to_string(),
                commits: n,
                commits_a: commits_of[a as usize],
                commits_b: commits_of[b as usize],
            })
        })
        .collect();
    together.sort_by(|x, y| {
        y.commits
            .cmp(&x.commits)
            .then_with(|| (&x.a, &x.b).cmp(&(&y.a, &y.b)))
    });
    together.truncate(SHOWN);
    HistoryReport {
        unavailable: None,
        commits: counted,
        from: log.commits.last().map(|c| day(c.time)),
        to: log.commits.first().map(|c| day(c.time)),
        complete: !log.shallow && !log.capped && !log.timed_out,
        limits: limits(log),
        bulk_commits: bulk,
        hot,
        together,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::history::Commit;
    use std::time::Duration;

    fn unit(id: &str, deps: &[&str]) -> Unit {
        Unit {
            id: id.to_string(),
            language: "Python".into(),
            files: vec![format!("{id}.py")],
            code: 1,
            depends_on: deps.iter().map(|d| d.to_string()).collect(),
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

    fn log(commits: &[Vec<&str>]) -> Log {
        Log {
            commits: commits
                .iter()
                .map(|files| Commit {
                    time: 0,
                    files: files.iter().map(ToString::to_string).collect(),
                })
                .collect(),
            shallow: false,
            capped: false,
            timed_out: false,
            max_commits: 10,
            max_time: Duration::from_secs(1),
        }
    }

    #[test]
    fn two_commits_together_may_be_chance() {
        let units = [unit("a", &[]), unit("c", &[])];
        let h = analyze(&log(&[vec!["a.py", "c.py"], vec!["a.py", "c.py"]]), &units);
        assert!(h.together.is_empty());
        let h = analyze(&log(&vec![vec!["a.py", "c.py"]; 3]), &units);
        assert_eq!(h.together.len(), 1);
    }

    #[test]
    fn files_that_mostly_change_apart_are_not_a_pair() {
        let units = [unit("a", &[]), unit("c", &[])];
        let mut commits = vec![vec!["a.py", "c.py"]; 3];
        commits.extend(vec![vec!["c.py"]; 4]);
        commits.extend(vec![vec!["a.py"]; 4]);
        assert!(analyze(&log(&commits), &units).together.is_empty());
    }

    #[test]
    fn modules_that_import_each_other_either_way_are_not_hidden() {
        let units = [unit("a", &["c"]), unit("c", &[])];
        assert!(
            analyze(&log(&vec![vec!["a.py", "c.py"]; 5]), &units)
                .together
                .is_empty()
        );
    }

    #[test]
    fn files_outside_the_modules_are_not_counted() {
        let units = [unit("a", &[])];
        let h = analyze(&log(&vec![vec!["a.py", "README.md"]; 3]), &units);
        assert_eq!(h.hot.len(), 1);
        assert!(h.together.is_empty());
    }
}
