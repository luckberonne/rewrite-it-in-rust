//! The files the programs write: where each run puts them, and collecting them when it ends.
//!
//! Two ways to say which files count. `{out}` in the commands is an empty directory, new for each
//! run; a file next to it, such as `{out}.log`, counts too. `[diff.files] compare` lists paths the programs write where they run. When a run ends,
//! its files move away, so the next one starts from the same place and can't see them. Both
//! programs get the same paths, so an output that mentions one doesn't differ because of that.

use super::compare::counted;
use super::exec::{CaseRun, RunOutput, at, broken};
use super::fresh;
use super::input::Original;
use super::spelling::Spelling;
use super::steps;
use super::time::Limit;
use super::tree::{Kind, Name, OUT_DIR, Scratch, Tree, show_path, take};
use super::written::{self, Written};
use super::{CaseSpec, DiffOptions};
use anyhow::{Context, Result, bail};
use ignore::gitignore::{Gitignore, GitignoreBuilder};
use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// `[diff.files]`: which files the programs write, and what not to compare in them.
#[derive(Debug, Clone, Default)]
pub struct FileRules {
    /// Files and directories the programs write, relative to where the commands run.
    pub compare: Vec<PathBuf>,
    pub ignore: Vec<Ignore>,
    pub ignore_permissions: bool,
}

/// A `.gitignore` pattern for files left out of the comparison.
#[derive(Debug, Clone)]
pub struct Ignore {
    pattern: String,
    matcher: Gitignore,
}

impl Ignore {
    pub fn new(pattern: &str) -> Result<Self> {
        let mut builder = GitignoreBuilder::new("");
        let added = builder.add_line(None, pattern);
        let matcher = added
            .and_then(|b| b.build())
            .with_context(|| format!("invalid ignore pattern `{pattern}`"))?;
        if matcher.num_ignores() != 1 {
            bail!("ignore pattern `{pattern}` matches nothing: write one path or glob per entry");
        }
        Ok(Ignore {
            pattern: pattern.to_string(),
            matcher,
        })
    }

    pub(super) fn matches(&self, path: &Path, is_dir: bool) -> bool {
        // Patterns start at a directory of the contract. For a path from elsewhere, its name.
        let path = match path.file_name() {
            Some(name) if path.has_root() => Path::new(name),
            _ => path,
        };
        self.matcher
            .matched_path_or_any_parents(path, is_dir)
            .is_ignore()
    }
}

impl FileRules {
    /// Everything that can hide a difference between files, for the report. The numbers that
    /// `ignored` and the methods below it return are positions in this list.
    pub(crate) fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .ignore
            .iter()
            .map(|i| format!("ignore `{}`", i.pattern))
            .collect();
        names.push("ignore_permissions".to_string());
        names.push("the path of {out}, written in another form".to_string());
        names
    }

    pub(super) fn ignored(&self, name: &Name, is_dir: bool) -> Option<usize> {
        // `{out}` itself is there in both runs, or that is a difference.
        let path = name.inner()?;
        self.ignore.iter().position(|i| i.matches(path, is_dir))
    }

    pub(super) fn permissions_rule(&self) -> usize {
        self.ignore.len()
    }

    pub(super) fn spelling_rule(&self) -> usize {
        self.ignore.len() + 1
    }
}

/// Where this tool keeps its files in a project.
const HOME: &str = ".riir";

/// `{out}` in a command.
pub(super) const OUT: &str = "{out}";

/// Whether a case writes to `{out}` through its arguments or its environment.
fn case_uses_out(case: &CaseSpec, opts: &DiffOptions) -> bool {
    let mut env = opts.env.iter().chain(&case.env);
    case.args.contains(OUT) || env.any(|(_, value)| value.contains(OUT))
}

/// Where one run works.
#[derive(Default)]
pub(super) struct Place {
    /// The directory that `{out}` stands for.
    pub(super) out: Option<PathBuf>,
    /// The files it writes are compared, so it has to be over before they are collected.
    pub(super) collects: bool,
    /// Where the commands start, when it is not the project (`cwd = "fresh"`).
    pub(super) cwd: Option<PathBuf>,
    /// The project, when `{root}` has to name it.
    pub(super) root: Option<PathBuf>,
    /// What was copied into `cwd`, to leave out of the comparison what nobody touched.
    pub(super) fixture: Option<PathBuf>,
}

pub(super) struct Files<'a> {
    opts: &'a DiffOptions,
    /// Holds the `{out}` directories.
    outs: Option<Scratch>,
    /// Holds what the programs wrote in `compare`. In the project, because a file can only be
    /// moved, instead of copied, within a file system.
    kept: Option<Scratch>,
}

impl Drop for Files<'_> {
    fn drop(&mut self) {
        if self.kept.take().is_some() {
            // Only goes away if it is empty: it also holds findings and the history.
            let _ = std::fs::remove_dir(at(self.opts.dir.as_deref(), Path::new(HOME)));
        }
    }
}

impl<'a> Files<'a> {
    /// Check the contract, before anything runs.
    pub(super) fn new(opts: &'a DiffOptions, cases: &[CaseSpec]) -> Result<Self> {
        if opts.old.contains(OUT) != opts.new.contains(OUT) {
            let (with, without) = if opts.old.contains(OUT) {
                ("old", "new")
            } else {
                ("new", "old")
            };
            bail!(
                "`{with}` writes to {OUT} and `{without}` does not: both programs need it, or \
                 there is nothing to compare its files with"
            );
        }
        steps::check(opts, cases)?;
        fresh::check(opts, cases)?;
        let uses_out =
            opts.fresh || opts.old.contains(OUT) || cases.iter().any(|c| case_uses_out(c, opts));
        let dir = opts.dir.as_deref();
        for (i, path) in opts.files.compare.iter().enumerate() {
            if let Some(other) = opts.files.compare[..i]
                .iter()
                .find(|other| path.starts_with(other) || other.starts_with(path))
            {
                bail!(
                    "[diff.files] compare lists `{}` and `{}`: one is inside the other",
                    other.display(),
                    path.display()
                );
            }
            check_listed(dir, path)?;
        }
        let kept = if opts.files.compare.is_empty() {
            None
        } else {
            Some(fresh_dir(&at(dir, Path::new(HOME)), "run")?)
        };
        let outs = if uses_out {
            Some(fresh_temp_dir()?)
        } else {
            None
        };
        Ok(Files { opts, outs, kept })
    }

    /// The contract asks to compare files.
    pub(super) fn compares(&self) -> bool {
        self.outs.is_some() || self.kept.is_some()
    }

    /// Run a program on a case, collect what it wrote, and put its input back.
    pub(super) fn run(
        &self,
        label: &str,
        template: &str,
        case: &CaseSpec,
        index: usize,
        limit: Limit,
        original: Option<&Original>,
    ) -> RunOutput {
        let place = match self.prepare(template, case, index) {
            Ok(place) => place,
            Err(e) => return RunOutput::failed(format!("{e:#}")),
        };
        let mut ran = steps::run(template, case, limit, self.opts, &place);
        if place.collects {
            ran.files = self.collect(label, index, &place);
            ran.spell(self.opts);
        }
        if let Some(original) = original {
            original.check(&mut ran.files);
        }
        ran
    }

    /// An empty `{out}`, and nothing in the places listed in `compare`.
    fn prepare(&self, template: &str, case: &CaseSpec, index: usize) -> Result<Place> {
        let mut place = Place {
            collects: self.kept.is_some(),
            ..Place::default()
        };
        for path in &self.opts.files.compare {
            // The run before this one was over, and its files had been moved.
            if at(self.opts.dir.as_deref(), path)
                .symlink_metadata()
                .is_ok()
            {
                bail!(
                    "`{}` came back after the previous run: something still writes it",
                    path.display()
                );
            }
        }
        if let Some(outs) = self
            .outs
            .as_ref()
            .filter(|_| self.opts.fresh || template.contains(OUT) || case_uses_out(case, self.opts))
        {
            let holder = outs.0.join(index.to_string());
            let out = holder.join(OUT_DIR);
            std::fs::create_dir(&holder)
                .and_then(|()| std::fs::create_dir(&out))
                .with_context(|| format!("cannot create {}", out.display()))?;
            if self.opts.fresh {
                self.start_in(&out, case, &mut place)?;
            }
            place.out = Some(out);
            place.collects = true;
        }
        Ok(place)
    }

    /// Make `dir` the place where the commands of a run start, with the fixture of the case in it.
    fn start_in(&self, dir: &Path, case: &CaseSpec, place: &mut Place) -> Result<()> {
        if let Some(fixture) = fresh::fixture_of(case, self.opts) {
            let from = at(self.opts.dir.as_deref(), fixture);
            fresh::copy_tree(&from, dir)
                .with_context(|| format!("cannot copy the fixture `{}`", fixture.display()))?;
            place.fixture = Some(from);
        }
        place.cwd = Some(dir.to_path_buf());
        place.root = Some(fresh::root(self.opts));
        Ok(())
    }

    /// Move the files of a run away, and list them.
    fn collect(&self, label: &str, index: usize, place: &Place) -> Tree {
        let mut tree = Tree::default();
        if let (Some(outs), Some(out)) = (&self.outs, &place.out) {
            if let Some(fixture) = &place.fixture {
                fresh::prune_unchanged(out, fixture);
            }
            tree.spelling = Spelling::new(out, OUT);
            let holder = outs.0.join(index.to_string());
            let home = outs.0.join(format!("{index}-{label}"));
            move_into(&mut tree, Name::Out(PathBuf::new()), &holder, home);
        }
        if let Some(kept) = &self.kept {
            let dir = self.opts.dir.as_deref();
            for (i, path) in self.opts.files.compare.iter().enumerate() {
                let name = Name::Listed(name_on_disk(dir, path));
                let home = kept.0.join(format!("{index}-{label}-{i}"));
                move_into(&mut tree, name, &at(dir, path), home);
            }
        }
        tree
    }

    /// Compare what the first runs of both programs wrote. Nothing, if one of them did not finish:
    /// that is what the report has to say.
    /// `opts` are the ones for that case.
    pub(super) fn judge<'r>(&self, ran: &'r CaseRun, opts: &DiffOptions) -> Written<'r> {
        let (old, new) = (&ran.old, &ran.new);
        let finished = |r: &RunOutput| broken("", r).is_none();
        let edited = old.files.edits_input() || new.files.edits_input();
        if !(self.compares() || edited) || !finished(old) || !finished(new) {
            return Written::nothing(&old.files, &new.files);
        }
        let seeded = counted(ran, opts);
        let mut written = written::compare(&old.files, &new.files, ["old", "new"], &seeded);
        let spelling = &old.files.spelling;
        if !spelling.same_form(&new.files.spelling, [&old.spelled, &new.spelled]) {
            written.needs.insert(self.opts.files.spelling_rule());
        }
        written
    }

    /// Everything under comparison.
    pub(super) fn outputs(&self) -> Vec<Output<'_>> {
        // A fresh directory is there for the isolation too: nothing in it is not a typo.
        let out = self
            .outs
            .iter()
            .filter(|_| !self.opts.fresh)
            .map(|_| Output::Out);
        let listed = self.opts.files.compare.iter().map(|p| Output::Listed(p));
        out.chain(listed).collect()
    }

    /// Whether one of the runs left something there that gets compared.
    pub(super) fn wrote(&self, trees: &[&Tree], output: &Output<'_>) -> bool {
        trees.iter().any(|tree| {
            tree.entries.iter().any(|(name, entry)| {
                let is_dir = entry.kind == Kind::Dir;
                output.holds(name, is_dir) && self.opts.files.ignored(name, is_dir).is_none()
            })
        })
    }
}

/// Something the contract compares.
pub(super) enum Output<'a> {
    Out,
    /// A path in `compare`.
    Listed(&'a Path),
}

impl Output<'_> {
    fn holds(&self, name: &Name, is_dir: bool) -> bool {
        match (self, name) {
            // The directory itself was ours, unless they put something else there.
            (Output::Out, Name::Out(_)) => name.inner().is_some() || !is_dir,
            (Output::Listed(listed), Name::Listed(path)) => same_place(path, listed),
            _ => false,
        }
    }

    /// The problem when no case wrote it. Two programs that write nothing agree on everything, so
    /// a typo in a path would pass forever.
    pub(super) fn never_written(&self) -> String {
        match self {
            Output::Out => {
                format!("no case wrote anything to compare in {OUT}: check how the commands use it")
            }
            Output::Listed(path) => format!(
                "no case wrote `{}`, listed in [diff.files] compare: fix the path, add a case that \
                 writes it, or remove it",
                show_path(path)
            ),
        }
    }
}

fn same_place(written: &Path, listed: &Path) -> bool {
    let lower = |p: &Path| PathBuf::from(show_path(p).to_lowercase());
    written.starts_with(listed) || lower(written).starts_with(lower(listed))
}

/// Move what a run left at `from` to `home`, a new directory, and list it there as `name`.
fn move_into(tree: &mut Tree, name: Name, from: &Path, home: PathBuf) {
    let to = home.join("files");
    match std::fs::create_dir_all(&home).and_then(|()| take(from, &to)) {
        Ok(true) => tree.add(name, to),
        Ok(false) => {}
        Err(e) => tree.errors.push((name, e.to_string())),
    }
    tree.kept.push(Scratch(home));
}

/// A path in `compare`: inside the project, in a directory that exists, and not there yet.
fn check_listed(dir: Option<&Path>, path: &Path) -> Result<()> {
    let shown = path.display();
    let plain = path
        .components()
        .all(|c| matches!(c, Component::Normal(_) | Component::CurDir));
    if !plain || path.file_name().is_none() {
        bail!(
            "[diff.files] compare: `{shown}` must be a path inside the directory where the commands \
             run. For anything else, use {OUT} in the commands"
        );
    }
    let full = at(dir, path);
    if full.symlink_metadata().is_ok() {
        bail!(
            "[diff.files] compare: `{shown}` is already there, so nothing would tell who wrote it. \
             Delete it, or write to {OUT} instead"
        );
    }
    let parent = path.parent().unwrap_or(Path::new(""));
    if !parent.as_os_str().is_empty() && !at(dir, parent).is_dir() {
        bail!(
            "[diff.files] compare: `{shown}` is in `{0}`, which does not exist. If the programs \
             create it, list `{0}`: everything in it is compared",
            parent.display()
        );
    }
    Ok(())
}

/// The name `path` has on disk. A file system that ignores case finds `Out.json` when asked for
/// `out.json`; for anyone who copies it to another one, they are different files.
fn name_on_disk(dir: Option<&Path>, path: &Path) -> PathBuf {
    let path: PathBuf = path
        .components()
        .filter(|c| *c != Component::CurDir)
        .collect();
    let full = at(dir, &path);
    let (Some(parent), Some(wanted)) = (full.parent(), path.file_name()) else {
        return path;
    };
    let names: Vec<_> = std::fs::read_dir(parent)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.file_name())
        .collect();
    let lower = |name: &OsStr| name.to_string_lossy().to_lowercase();
    if names.iter().any(|n| n == wanted) || full.symlink_metadata().is_err() {
        return path;
    }
    match names.iter().find(|n| lower(n) == lower(wanted)) {
        Some(name) => path.with_file_name(name),
        None => path,
    }
}

/// The directory for temporary files, by its real path: a program that asks where it is gets the
/// same answer as the one that only repeats what it was given.
fn temp_dir() -> PathBuf {
    let dir = std::env::temp_dir();
    let Ok(real) = std::fs::canonicalize(&dir) else {
        return dir;
    };
    // cmd can't use `\\?\C:\…`.
    match real.to_str().and_then(|p| p.strip_prefix(r"\\?\")) {
        Some(plain) if plain.as_bytes().get(1) == Some(&b':') => PathBuf::from(plain),
        Some(_) => dir,
        None => real,
    }
}

/// A new directory for temporary files.
pub(crate) fn fresh_temp_dir() -> Result<Scratch> {
    fresh_dir(&temp_dir(), "riir-files")
}

/// A new directory in `parent`, for this user only: outputs can be private.
fn fresh_dir(parent: &Path, prefix: &str) -> Result<Scratch> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    std::fs::create_dir_all(parent)
        .with_context(|| format!("cannot create {}", parent.display()))?;
    loop {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = parent.join(format!("{prefix}-{}-{n}", std::process::id()));
        match create_private(&dir) {
            Ok(()) => return Ok(Scratch(dir)),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(e).with_context(|| format!("cannot create {}", dir.display())),
        }
    }
}

#[cfg(unix)]
fn create_private(dir: &Path) -> std::io::Result<()> {
    let mut builder = std::fs::DirBuilder::new();
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(dir)
}

/// The temporary directory of Windows already belongs to the user.
#[cfg(not(unix))]
fn create_private(dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir(dir)
}
