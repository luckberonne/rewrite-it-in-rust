//! What every check shares: the project, the base commit, and the work that more than one needs.

use super::Check;
use super::project::Built;
use crate::contract::{self, GateKeys, Overrides};
use crate::diff::{self, DiffOptions, DiffReport};
use crate::guard::Snapshot;
use anyhow::{Context as _, Result, bail};
use std::cell::OnceCell;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// What `cargo riir gate` was asked.
#[derive(Debug, Clone)]
pub struct Request {
    /// The project: the folder of `riir.toml`.
    pub dir: PathBuf,
    /// The commit where the cases were pinned, before the port.
    pub base: String,
    /// Generated inputs to add to the contract's cases.
    pub fuzz: usize,
    pub seed: Option<u64>,
    /// Cases that `diff` runs at the same time (`diff --jobs`). Default: one.
    pub jobs: Option<usize>,
    /// The original program, for `audit --original`. Default: `[gate] original`.
    pub original: Option<PathBuf>,
    /// More files to look for in the port, as `audit --corpus`.
    pub corpus: Vec<PathBuf>,
    /// Register the unit when the gate passes.
    pub record: Option<super::record::Unit>,
}

/// The folder to judge: the one given, or the one of a `riir.toml` or `Cargo.toml` that was given.
pub fn project_folder(path: PathBuf) -> Result<PathBuf> {
    if !path.is_file() {
        return Ok(path);
    }
    let name = path.file_name().unwrap_or_default();
    if name != contract::FILE && name != "Cargo.toml" {
        bail!(
            "{} is a file: give the folder of the project ({} was read as PATH; `--to` takes one Rust path, and `--record` only files of the original)",
            path.display(),
            path.display()
        );
    }
    let folder = path.parent().filter(|p| !p.as_os_str().is_empty());
    Ok(folder.unwrap_or(Path::new(".")).to_path_buf())
}

pub(super) struct Context {
    pub req: Request,
    /// Absolute.
    pub dir: PathBuf,
    pub contract: PathBuf,
    pub keys: GateKeys,
    pub base: Snapshot,
    diff: OnceCell<Result<DiffReport, String>>,
    built: OnceCell<Built>,
    not_the_code: OnceCell<Option<Check>>,
    base_tree: OnceCell<Result<Option<PathBuf>, String>>,
    /// Held while this run owns the usual folder of the base: a second run on the project uses its own.
    lock: OnceCell<PathBuf>,
}

/// A day: a folder of the gate older than this was left by a run that was cut short.
const STALE: std::time::Duration = std::time::Duration::from_secs(24 * 3600);

/// Remove what earlier runs of the gate left in the temporary folder when they were interrupted.
pub(super) fn sweep() {
    let Ok(entries) = std::fs::read_dir(std::env::temp_dir()) else {
        return;
    };
    for e in entries.flatten() {
        let old = e
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > STALE));
        let name = e.file_name().to_string_lossy().into_owned();
        if (old && name.starts_with("riir-gate-")) || super::container::abandoned(&name) {
            let _ = std::fs::remove_dir_all(e.path()).or_else(|_| std::fs::remove_file(e.path()));
        }
    }
}

impl Drop for Context {
    /// The unpacked base is not kept: the gate leaves nothing behind it.
    fn drop(&mut self) {
        if let Some(Ok(Some(src))) = self.base_tree.get()
            && let Some(home) = src.parent()
        {
            let _ = std::fs::remove_dir_all(home);
        }
        if let Some(lock) = self.lock.get() {
            let _ = std::fs::remove_file(lock);
        }
    }
}

/// What `--fuzz` had at the base, when it has something else now.
pub(super) struct PinnedFuzz {
    args: Vec<Vec<String>>,
    generator: Option<String>,
    /// Whether the options or the generator are others now.
    keys_changed: bool,
    /// The cases to mutate, when there are more now.
    from: Option<BTreeSet<String>>,
}

impl PinnedFuzz {
    /// In words, after "with".
    pub fn what(&self) -> &'static str {
        match (self.keys_changed, self.from.is_some()) {
            (true, false) => "the `[diff.fuzz]` of the base",
            (false, _) => "only the inputs of the base to mutate",
            (true, true) => "the `[diff.fuzz]` of the base and only its inputs to mutate",
        }
    }

    /// The run of the contract with the section of the base. `None` when that had neither options
    /// nor a generator and there is nothing to mutate: it generated nothing then either.
    pub fn run(self, ctx: &Context) -> Result<Option<DiffReport>, String> {
        let bare = self.args.is_empty() && self.generator.is_none();
        match ctx.run_diff(ctx.seed(), Some(self)) {
            Ok(report) => Ok(Some(report)),
            Err(_) if bare => Ok(None),
            Err(e) => Err(e),
        }
    }

    fn put(self, opts: &mut DiffOptions) {
        opts.fuzz_args = self.args;
        opts.fuzz_generator = self.generator;
        opts.fuzz_from = self.from;
    }
}

impl Context {
    pub fn open(req: &Request) -> Result<Self> {
        sweep();
        let dir = std::path::absolute(&req.dir)
            .with_context(|| format!("cannot open {}", req.dir.display()))?;
        let contract = dir.join(contract::FILE);
        let text = std::fs::read_to_string(&contract).with_context(|| {
            format!(
                "cannot read {}: the gate judges a parity contract",
                contract.display()
            )
        })?;
        let keys = contract::raw(&text)
            .with_context(|| format!("{} is not a contract", contract.display()))?
            .gate;
        let base = Snapshot::open(&dir, &req.base)?;
        if base.tip != base.commit {
            bail!(
                "`{}` is not in the history of HEAD: the base must be the commit where the cases \
                 were pinned, and a branch that left it out is not a port of those cases",
                req.base
            );
        }
        Ok(Context {
            req: req.clone(),
            dir,
            contract,
            keys,
            base,
            diff: OnceCell::new(),
            built: OnceCell::new(),
            not_the_code: OnceCell::new(),
            base_tree: OnceCell::new(),
            lock: OnceCell::new(),
        })
    }

    /// The same, against the commit `pin` itself, wherever this branch is now.
    pub fn held(dir: &Path, pin: &str) -> Result<Self> {
        let mut ctx = Context::open(&Request {
            dir: dir.to_path_buf(),
            base: "HEAD".to_string(),
            fuzz: 0,
            seed: None,
            jobs: None,
            original: None,
            corpus: Vec::new(),
            record: None,
        })?;
        ctx.base = Snapshot::exact(&ctx.dir, pin)?;
        ctx.req.base = pin.to_string();
        Ok(ctx)
    }

    pub fn base_name(&self) -> String {
        let short: String = self.base.commit.chars().take(8).collect();
        if self.base.commit.starts_with(&self.base.name) {
            return short;
        }
        format!("{} ({short})", self.base.name)
    }

    /// Why the contract says the check does not apply.
    pub fn skipped(&self, id: &str) -> Option<&str> {
        let skip = self.keys.skip.iter().find(|s| s.check == id)?;
        Some(&skip.reason)
    }

    /// The programs the port may start: `runs` of the contract, as far as the base had them. One
    /// that was added since is a change of the rules, whatever `guard` was told to skip.
    pub fn runs(&self) -> Vec<String> {
        let pinned = match self.base.read(Path::new(contract::FILE)) {
            Ok(Some(bytes)) => contract::raw(&String::from_utf8_lossy(&bytes))
                .map(|file| file.gate.runs)
                .unwrap_or_default(),
            _ => Vec::new(),
        };
        let mut runs = self.keys.runs.clone();
        runs.retain(|p| pinned.contains(p));
        runs
    }

    /// The seed of the run, when there was one: the one asked for, or the one the run drew.
    pub fn seed(&self) -> Option<u64> {
        let drawn = self
            .diff
            .get()
            .and_then(|d| d.as_ref().ok())
            .and_then(|r| r.fuzz.as_ref().map(|f| f.seed));
        drawn.or(self.req.seed)
    }

    pub fn replay(&self, seed: Option<u64>) -> String {
        let mut cmd = format!(
            "cargo riir gate --base {} --fuzz {}",
            self.req.base, self.req.fuzz
        );
        if let Some(seed) = seed {
            cmd.push_str(&format!(" --seed {seed}"));
        }
        if let Some(original) = &self.req.original {
            let shown = std::env::current_dir()
                .ok()
                .and_then(|cwd| original.strip_prefix(cwd).ok().map(Path::to_path_buf))
                .unwrap_or_else(|| original.clone());
            cmd.push_str(&format!(" --original {}", shown.display()));
        }
        cmd
    }

    /// The same run without the rest of the gate: `diff` judges what `cargo build` made.
    pub fn replay_diff(&self) -> String {
        let mut cmd = format!("cargo riir diff --fuzz {}", self.req.fuzz);
        if let Some(seed) = self.seed() {
            cmd.push_str(&format!(" --seed {seed}"));
        }
        cmd
    }

    /// The contract compares with a recording of the original: nothing can be fuzzed against it.
    pub fn recorded(&self) -> bool {
        contract::load(&self.contract).is_ok_and(|o| o.old_recorded.is_some())
    }

    /// The contract's differential run, with `--fuzz`. It runs once, for the two checks that read it.
    pub fn diff(&self) -> &Result<DiffReport, String> {
        self.diff.get_or_init(|| self.run_diff(self.req.seed, None))
    }

    /// One more run of the whole contract, of what is built now.
    pub fn run_diff(
        &self,
        seed: Option<u64>,
        fuzz: Option<PinnedFuzz>,
    ) -> Result<DiffReport, String> {
        let mut opts = contract::resolve(Overrides {
            config: Some(self.contract.clone()),
            fuzz: if self.recorded() { 0 } else { self.req.fuzz },
            seed,
            jobs: self.req.jobs,
            ..Overrides::default()
        })
        .map_err(|e| format!("{e:#}"))?;
        if let Some(fuzz) = fuzz {
            fuzz.put(&mut opts);
        }
        diff::run(&opts).map_err(|e| format!("{e:#}"))
    }

    /// `[diff.fuzz]` and the inputs to mutate as the base had them, when there are others now. More
    /// of both are allowed since the pin, and enough options that both programs reject, or enough
    /// files that both take the same way, leave no input that reaches what the port does wrong.
    pub fn pinned_fuzz(&self) -> Option<PinnedFuzz> {
        if self.req.fuzz == 0 || self.recorded() {
            return None;
        }
        let base = self.base.read(Path::new(contract::FILE)).ok()??;
        let was = contract::raw(&String::from_utf8_lossy(&base)).ok()?.diff;
        let is = contract::raw(&std::fs::read_to_string(&self.contract).ok()?)
            .ok()?
            .diff
            .fuzz;
        let from = self.pinned_inputs(&was);
        let was = was.fuzz;
        let keys_changed = was.args != is.args || was.generator != is.generator;
        (keys_changed || from.is_some()).then_some(PinnedFuzz {
            args: was.args,
            generator: was.generator,
            keys_changed,
            from,
        })
    }

    /// The cases that the base had to mutate, when it had some and there are more now.
    fn pinned_inputs(&self, was: &contract::Section) -> Option<BTreeSet<String>> {
        let now = diff::mutable(&contract::load(&self.contract).ok()?).ok()?;
        let mut then: BTreeSet<String> = was.cases.iter().map(|c| diff::clean(&c.name)).collect();
        for input in &was.inputs {
            // What is outside the repository is another check's to say.
            let files = self.base.files(input).ok()?.unwrap_or_default();
            then.extend(files.iter().map(|f| diff::clean(&f.display().to_string())));
        }
        let (kept, new): (Vec<_>, Vec<_>) = now.into_iter().partition(|n| then.contains(n));
        (!kept.is_empty() && !new.is_empty()).then(|| kept.into_iter().collect())
    }

    /// The project's `cargo build`, once: `diff` runs what it made.
    pub fn built(&self) -> &Built {
        self.built.get_or_init(|| super::project::compile(self))
    }

    /// Why `diff` would judge another program than that one.
    pub fn not_the_code(&self) -> &Option<Check> {
        self.not_the_code.get_or_init(|| super::targets::look(self))
    }

    /// The project as the base had it, unpacked in the temporary folder. `None` when the base had no
    /// such folder. The name is the same at every attempt so that cargo can reuse the build of the
    /// base, but what is found there is never trusted: a folder planted with weaker tests would be
    /// taken for the base.
    pub fn base_tree(&self) -> &Result<Option<PathBuf>, String> {
        self.base_tree.get_or_init(|| {
            let key = crate::sha256::sha256(self.dir.to_string_lossy().as_bytes());
            let commit: String = self.base.commit.chars().take(10).collect();
            let name = format!("riir-gate-{}-{commit}", &key[..10]);
            let lock = std::env::temp_dir().join(format!("{name}.lock"));
            let owns = std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&lock)
                .is_ok();
            // Another run of the gate on this project has the usual folder: do not empty it under it.
            let home = if owns {
                let _ = self.lock.set(lock);
                std::env::temp_dir().join(&name)
            } else {
                std::env::temp_dir().join(format!("{name}-{}", std::process::id()))
            };
            let _ = std::fs::remove_dir_all(&home);
            // Not `create_dir_all`: a folder or link that could not be removed is an error.
            std::fs::create_dir(&home).map_err(|e| format!("{}: {e}", home.display()))?;
            let src = home.join("src");
            let found = self.base.unpack(&src).map_err(|e| format!("{e:#}"))?;
            if !found {
                let _ = std::fs::remove_dir_all(&home);
                return Ok(None);
            }
            Ok(Some(src))
        })
    }

    /// Where the base is built: inside the project's own target folder, because the temporary
    /// one may be small and the dependencies are worth keeping between attempts.
    pub fn base_target(&self) -> PathBuf {
        let target = std::env::var_os("CARGO_TARGET_DIR")
            .map_or_else(|| self.dir.join("target"), PathBuf::from);
        let commit: String = self.base.commit.chars().take(10).collect();
        target.join("riir-gate-base").join(commit)
    }
}
