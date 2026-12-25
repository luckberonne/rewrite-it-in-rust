//! Input files that several cases use while they run at the same time.
//!
//! A program may edit its input, and it is put back after the run: a case running beside it would
//! have read what the other wrote. So such files are shared only with `cwd = "fresh"`, and only
//! while nothing writes them. Each is read before the first program starts, and every result is
//! held to the state the file had then. The time of the last change of the inode cannot be set
//! back by a program, so a write that was undone shows as well, and the folder's shows a file made
//! or removed next to the input (a backup, a lock). Where there is no such time, nothing is shared.

use super::super::exec::at;
use super::super::input::Original;
use super::super::{CaseSpec, DiffOptions};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

/// Device, inode and the two times, of a file and of its folder, by the name given and behind links.
type Stamp = Vec<(u64, u64, i64, i64, i64, i64)>;

struct File {
    path: PathBuf,
    /// Every way the cases name it, from where the tool runs.
    names: Vec<PathBuf>,
    before: Stamp,
    written: AtomicBool,
}

#[derive(Default)]
pub(in crate::diff) struct Shared {
    files: Vec<File>,
    /// For each case, which of `files` it uses.
    of_case: Vec<Vec<usize>>,
    /// The inputs as they were, by the name a case gives them.
    originals: HashMap<PathBuf, Original>,
}

impl Shared {
    /// The files of `lanes` that more than one case uses and that can be watched.
    pub(super) fn new(opts: &DiffOptions, specs: &[CaseSpec], lanes: &[Vec<PathBuf>]) -> Self {
        let mut shared = Shared {
            of_case: vec![Vec::new(); specs.len()],
            ..Shared::default()
        };
        if !opts.fresh {
            return shared;
        }
        let mut users: BTreeMap<&PathBuf, Vec<usize>> = BTreeMap::new();
        for (case, files) in lanes.iter().enumerate() {
            for file in files {
                let used = users.entry(file).or_default();
                if used.last() != Some(&case) {
                    used.push(case);
                }
            }
        }
        for (path, cases) in users.into_iter().filter(|(_, cases)| cases.len() > 1) {
            let given: Vec<&PathBuf> = cases
                .iter()
                .filter_map(|c| specs.get(*c))
                .flat_map(|c| c.input.iter().chain(&c.stdin))
                .filter(|name| real(&at(opts.dir.as_deref(), name)) == *path)
                .collect();
            let mut names: Vec<PathBuf> = given
                .iter()
                .map(|name| at(opts.dir.as_deref(), name))
                .chain([path.clone()])
                .collect();
            names.sort();
            names.dedup();
            // Stamped first: a write between the two is then seen.
            let Some(before) = stamp(&names) else {
                continue;
            };
            let read: Vec<(PathBuf, Original)> = given
                .iter()
                .filter_map(|name| {
                    let original = Original::read(name, at(opts.dir.as_deref(), name)).ok()?;
                    Some(((*name).clone(), original))
                })
                .filter(|(_, original)| original.can_be_put_back())
                .collect();
            if read.len() < given.len() {
                continue;
            }
            shared.originals.extend(read);
            let index = shared.files.len();
            shared.files.push(File {
                path: path.clone(),
                names,
                before,
                written: AtomicBool::new(false),
            });
            for case in cases {
                if let Some(used) = shared.of_case.get_mut(case) {
                    used.push(index);
                }
            }
        }
        shared
    }

    pub(super) fn holds(&self, path: &Path) -> bool {
        self.files.iter().any(|f| f.path == path)
    }

    fn of(&self, case: usize) -> impl Iterator<Item = &File> {
        let used = self.of_case.get(case).into_iter().flatten();
        used.filter_map(|i| self.files.get(*i))
    }

    /// The input of a case as it was before any program ran, when it shares it.
    pub(in crate::diff) fn original(&self, case: &CaseSpec) -> Option<&Original> {
        self.originals.get(case.input.as_ref()?)
    }

    /// A file of the case is known to be written by a program: the case runs alone.
    pub(super) fn written(&self, case: usize) -> bool {
        self.of(case).any(|f| f.written.load(Ordering::SeqCst))
    }

    /// Whether a file that the case shares was written since the run began. Asked when the case is
    /// over: whoever wrote early enough to be read has left a trace by then.
    pub(super) fn disturbed(&self, case: usize) -> bool {
        let mut disturbed = false;
        for file in self.of(case) {
            if file.written.load(Ordering::SeqCst)
                || stamp(&file.names).as_ref() != Some(&file.before)
            {
                file.written.store(true, Ordering::SeqCst);
                disturbed = true;
            }
        }
        disturbed
    }
}

/// The real path of a file: two names for one file are one file.
pub(super) fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(unix)]
fn stamp(names: &[PathBuf]) -> Option<Stamp> {
    use std::os::unix::fs::MetadataExt;
    let of = |m: std::fs::Metadata| {
        (
            m.dev(),
            m.ino(),
            m.mtime(),
            m.mtime_nsec(),
            m.ctime(),
            m.ctime_nsec(),
        )
    };
    let mut all = Vec::new();
    for name in names {
        let folder = match name.parent() {
            Some(p) if !p.as_os_str().is_empty() => p,
            _ => Path::new("."),
        };
        all.push(of(std::fs::symlink_metadata(name).ok()?));
        all.push(of(std::fs::metadata(folder).ok()?));
    }
    Some(all)
}

#[cfg(not(unix))]
fn stamp(_: &[PathBuf]) -> Option<Stamp> {
    None
}
