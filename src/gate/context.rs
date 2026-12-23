//! What every check shares: the project, the base commit, and the work that more than one needs.

use super::project::Built;
use crate::contract::{self, GateKeys, Overrides};
use crate::diff::{self, DiffReport};
use crate::guard::Snapshot;
use anyhow::{Context as _, Result, bail};
use std::cell::OnceCell;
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
    /// The original program, for `audit --original`. Default: `[gate] original`.
    pub original: Option<PathBuf>,
    /// More files to look for in the port, as `audit --corpus`.
    pub corpus: Vec<PathBuf>,
    /// Register the unit when the gate passes.
    pub record: Option<super::record::Unit>,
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
    base_tree: OnceCell<Result<Option<PathBuf>, String>>,
}

impl Context {
    pub fn open(req: &Request) -> Result<Self> {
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
            base_tree: OnceCell::new(),
        })
    }

    pub fn base_name(&self) -> String {
        let short: String = self.base.commit.chars().take(8).collect();
        format!("{} ({short})", self.base.name)
    }

    /// Why the contract says the check does not apply.
    pub fn skipped(&self, id: &str) -> Option<&str> {
        let skip = self.keys.skip.iter().find(|s| s.check == id)?;
        Some(&skip.reason)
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

    /// The contract's differential run, with `--fuzz`. It runs once, for the two checks that read it.
    pub fn diff(&self) -> &Result<DiffReport, String> {
        self.diff.get_or_init(|| {
            let opts = contract::resolve(Overrides {
                config: Some(self.contract.clone()),
                fuzz: self.req.fuzz,
                seed: self.req.seed,
                ..Overrides::default()
            })
            .map_err(|e| format!("{e:#}"))?;
            diff::run(&opts).map_err(|e| format!("{e:#}"))
        })
    }

    /// The project's `cargo build`, once: `diff` runs what it made.
    pub fn built(&self) -> &Built {
        self.built.get_or_init(|| super::project::compile(self))
    }

    /// The project as the base had it, unpacked in the temporary folder so that the same files are
    /// reused at the next attempt. `None` when the base had no such folder.
    pub fn base_tree(&self) -> &Result<Option<PathBuf>, String> {
        self.base_tree.get_or_init(|| {
            let key = crate::sha256::sha256(self.dir.to_string_lossy().as_bytes());
            let commit: String = self.base.commit.chars().take(10).collect();
            let home = std::env::temp_dir().join(format!("riir-gate-{}-{commit}", &key[..10]));
            let src = home.join("src");
            if src.is_dir() {
                return Ok(Some(src));
            }
            // Unpack beside the final place and move it: a run cut short leaves no half tree.
            let part = home.join("part");
            let _ = std::fs::remove_dir_all(&part);
            let found = self.base.unpack(&part).map_err(|e| format!("{e:#}"))?;
            if !found {
                return Ok(None);
            }
            std::fs::rename(&part, &src).map_err(|e| e.to_string())?;
            Ok(Some(src))
        })
    }

    /// Where the base is built, apart from the project's `target`.
    pub fn base_target(&self, tree: &Path) -> PathBuf {
        tree.parent().unwrap_or(tree).join("target")
    }
}
