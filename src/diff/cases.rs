//! The cases to run: corpus files, the entries of the contract and generated inputs.

use super::exec::{at, quoted_placeholder};
use super::{Accept, CaseSpec, DiffOptions};
use anyhow::{Context, Result, bail};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Every regular file under the given paths, sorted, hidden files skipped.
pub fn collect_inputs(paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    /// Each directory and each file once, by its real path: a symlinked directory can point
    /// back up the tree, and overlapping `--inputs` would run the same case twice.
    struct Walk {
        dirs: HashSet<PathBuf>,
        files: HashSet<PathBuf>,
        out: Vec<PathBuf>,
    }
    impl Walk {
        fn file(&mut self, p: PathBuf) {
            let real = std::fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
            if self.files.insert(real) {
                self.out.push(p);
            }
        }
        fn dir(&mut self, dir: &Path) -> Result<()> {
            let real = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
            if !self.dirs.insert(real) {
                return Ok(());
            }
            let mut entries: Vec<_> = std::fs::read_dir(dir)
                .with_context(|| format!("cannot read {}", dir.display()))?
                .flatten()
                .collect();
            entries.sort_by_key(|e| e.path());
            for e in entries {
                let p = e.path();
                if e.file_name().to_string_lossy().starts_with('.') {
                    continue;
                }
                if p.is_dir() {
                    self.dir(&p)?;
                } else if p.is_file() {
                    self.file(p);
                }
            }
            Ok(())
        }
    }
    let mut walk = Walk {
        dirs: HashSet::new(),
        files: HashSet::new(),
        out: Vec::new(),
    };
    for p in paths {
        if p.is_dir() {
            walk.dir(p)?;
        } else if p.is_file() {
            walk.file(p.clone());
        } else {
            bail!("input not found: {}", p.display());
        }
    }
    if walk.out.is_empty() {
        bail!("no input files found");
    }
    Ok(walk.out)
}

/// A name as it is compared: `./a/b`, `a/b` and, on Windows, `a\b` are the same case.
pub(super) fn clean(name: &str) -> String {
    let name = name.trim_start_matches("./");
    if cfg!(windows) {
        name.replace('\\', "/")
    } else {
        name.to_string()
    }
}

/// The contract's accept entry for a case, if it has one.
pub(super) fn accept_for<'a>(opts: &'a DiffOptions, name: &str) -> Option<&'a Accept> {
    opts.accept.iter().find(|a| clean(&a.case) == clean(name))
}

/// Corpus files first, then the contract's own cases. Everything checked before anything runs.
pub(super) fn build_cases(opts: &DiffOptions) -> Result<Vec<CaseSpec>> {
    let dir = opts.dir.as_deref();
    let mut cases = Vec::new();
    if !opts.inputs.is_empty() {
        let roots: Vec<PathBuf> = opts.inputs.iter().map(|p| at(dir, p)).collect();
        for file in collect_inputs(&roots)? {
            // Relative to where the commands run, so names and paths stay short and portable.
            let rel = dir
                .and_then(|d| file.strip_prefix(d).ok())
                .map_or_else(|| file.clone(), Path::to_path_buf);
            cases.push(CaseSpec {
                name: rel.display().to_string(),
                input: Some(rel),
                ..CaseSpec::default()
            });
        }
    }
    cases.extend(opts.cases.iter().cloned());
    if cases.is_empty() {
        bail!(
            "nothing to compare: give --inputs, or add inputs or [[diff.case]] entries to riir.toml"
        );
    }

    let mut seen = HashSet::new();
    for case in &cases {
        if !seen.insert(clean(&case.name)) {
            bail!(
                "two cases are called `{}`: give each case its own name",
                case.name
            );
        }
        if quoted_placeholder(&case.args) {
            bail!("case `{}`: don't put quotes around {{}}", case.name);
        }
        if case.input.is_none() && case.args.contains("{}") {
            bail!("case `{}` uses {{}} but has no input", case.name);
        }
        for path in case.input.iter().chain(&case.stdin) {
            if !at(dir, path).is_file() {
                bail!("case `{}`: file not found: {}", case.name, path.display());
            }
        }
    }
    Ok(cases)
}

/// Where failing generated inputs are kept, inside the project.
pub const FINDINGS: &str = ".riir/findings";

/// Generated inputs live in a scratch directory that goes away with the run.
pub(super) struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) struct Fuzzed {
    pub(super) seed: u64,
    pub(super) seeds: usize,
    pub(super) accepted_skipped: usize,
    pub(super) _scratch: Scratch,
    /// The case to run, the seed case's name, the mutations and the bytes.
    pub(super) cases: Vec<(CaseSpec, String, Vec<String>, Vec<u8>)>,
}

/// Mutate the corpus into `opts.fuzz` new cases. A case seeds mutations through its input file
/// or, without one, its stdin file; its arguments and environment carry over. Accepted cases seed
/// nothing: most of their mutants would fail for the reason already on record.
pub(super) fn fuzz_cases(opts: &DiffOptions, corpus: &[CaseSpec]) -> Result<Fuzzed> {
    let dir = opts.dir.as_deref();
    let seed = opts.seed.unwrap_or_else(crate::fuzz::fresh_seed);
    let mut templates = Vec::new();
    let mut contents = Vec::new();
    let mut accepted_skipped = 0;
    for case in corpus {
        let Some(path) = case.input.as_ref().or(case.stdin.as_ref()) else {
            continue;
        };
        let full = at(dir, path);
        let small = std::fs::metadata(&full).is_ok_and(|m| m.len() <= crate::fuzz::MAX_SEED as u64);
        if !small {
            continue;
        }
        if accept_for(opts, &case.name).is_some() {
            accepted_skipped += 1;
            continue;
        }
        let data =
            std::fs::read(&full).with_context(|| format!("cannot read {}", full.display()))?;
        templates.push(case);
        contents.push(data);
    }
    if templates.is_empty() {
        bail!(
            "--fuzz mutates corpus files (or the stdin files of cases), and there are none of at most {} KiB{}",
            crate::fuzz::MAX_SEED / 1024,
            if accepted_skipped > 0 {
                " outside the [[diff.accept]] entries"
            } else {
                ""
            }
        );
    }
    // Numbered, because one process can run several diffs at once with the same seed.
    static RUN: AtomicUsize = AtomicUsize::new(0);
    let run = RUN.fetch_add(1, Ordering::Relaxed);
    let scratch = Scratch(
        std::env::temp_dir().join(format!("riir-fuzz-{}-{run}-{seed}", std::process::id())),
    );
    let _ = std::fs::remove_dir_all(&scratch.0);
    std::fs::create_dir_all(&scratch.0)
        .with_context(|| format!("cannot create {}", scratch.0.display()))?;
    let mut cases = Vec::new();
    for (i, m) in crate::fuzz::generate(&contents, opts.fuzz, seed)
        .into_iter()
        .enumerate()
    {
        let template = templates[m.from];
        let source = template.input.as_ref().or(template.stdin.as_ref());
        let file = scratch
            .0
            .join(fuzz_file_name(seed, i, source.map(PathBuf::as_path)));
        std::fs::write(&file, &m.data)
            .with_context(|| format!("cannot write {}", file.display()))?;
        let mut spec = template.clone();
        spec.name = format!("fuzz:{seed}:{i}");
        if spec.input.is_some() {
            spec.input = Some(file);
        } else {
            spec.stdin = Some(file);
        }
        let ops = m.ops.iter().map(|o| o.to_string()).collect();
        cases.push((spec, template.name.clone(), ops, m.data));
    }
    Ok(Fuzzed {
        seed,
        seeds: templates.len(),
        accepted_skipped,
        _scratch: scratch,
        cases,
    })
}

/// `fuzz-<seed>-<n>`, with the seed file's extension: some programs look at it.
pub(super) fn fuzz_file_name(seed: u64, i: usize, source: Option<&Path>) -> String {
    match source.and_then(Path::extension) {
        Some(ext) => format!("fuzz-{seed}-{i}.{}", ext.to_string_lossy()),
        None => format!("fuzz-{seed}-{i}"),
    }
}

/// Keep a failing generated input, in one step: it is replaced while it shrinks, and the user can
/// interrupt that at any time. Returns its path as reported, or `None` if it can't be written.
pub(super) fn save_finding(
    opts: &DiffOptions,
    seed: u64,
    i: usize,
    spec: &CaseSpec,
    data: &[u8],
) -> Option<String> {
    let rel = Path::new(FINDINGS).join(fuzz_file_name(
        seed,
        i,
        spec.input.as_deref().or(spec.stdin.as_deref()),
    ));
    let full = at(opts.dir.as_deref(), &rel);
    std::fs::create_dir_all(full.parent()?).ok()?;
    let part = full.with_file_name(format!(".{}.part", full.file_name()?.to_string_lossy()));
    std::fs::write(&part, data).ok()?;
    std::fs::rename(&part, &full).ok()?;
    Some(rel.display().to_string())
}
