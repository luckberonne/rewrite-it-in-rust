//! The cases to run: corpus files, the entries of the contract and generated inputs.

use super::FuzzArgs;
use super::exec::{at, quoted_placeholder};
use super::files::fresh_temp_dir;
use super::fuzz_args::{self, ArgSet};
use super::generator::{self, FuzzGenerator};
use super::tree::Scratch;
use super::{Accept, CaseSpec, DiffOptions};
use crate::http::Requests;
use anyhow::{Context, Result, bail};
use std::collections::HashSet;
use std::path::{Path, PathBuf};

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
pub(crate) fn clean(name: &str) -> String {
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
        let here = dir.map_or_else(|| std::env::current_dir().ok(), |d| Some(d.to_path_buf()));
        let files = collect_inputs(&roots).map_err(|e| match opts.cases.len() {
            0 => e,
            n => anyhow::anyhow!(
                "{e:#}: `inputs` of the contract or `--inputs` names it. Put a file there, or take `inputs` out if the {n} [[diff.case]] are all there is (`unit pin` needs something for `--fuzz` then: a case with `input` or `stdin`, or a `generator`)"
            ),
        })?;
        for file in files {
            // Relative to where the commands run, so names and paths stay short and portable.
            let rel = dir
                .and_then(|d| file.strip_prefix(d).ok())
                .map_or_else(|| file.clone(), Path::to_path_buf);
            // A name that starts at the root of the disk is another one on every machine.
            let name = here.as_deref().and_then(|h| rel.strip_prefix(h).ok());
            cases.push(CaseSpec {
                name: name.unwrap_or(&rel).display().to_string(),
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

    let requests = [&opts.old, &opts.new].map(|command| crate::http::requests_of(command));
    let mut seen = HashSet::new();
    for case in &cases {
        if !seen.insert(clean(&case.name)) {
            bail!(
                "two cases are called `{}`: give each case its own name",
                case.name
            );
        }
        if let Some(placeholder) = quoted_placeholder(&case.args) {
            bail!(
                "case `{}`: don't put quotes around {placeholder}",
                case.name
            );
        }
        if case.input.is_none() && case.args.contains("{}") {
            bail!("case `{}` uses {{}} but has no input", case.name);
        }
        let sent = |path: &PathBuf| {
            requests.iter().flatten().any(|from| match from {
                Requests::Input => case.input.as_ref() == Some(path),
                Requests::Piped { input } => match &case.stdin {
                    Some(stdin) => stdin == path,
                    None => *input,
                },
            })
        };
        for path in case.input.iter().chain(&case.stdin) {
            let path_here = at(dir, path);
            if !path_here.is_file() {
                bail!("case `{}`: file not found: {}", case.name, path.display());
            }
            if sent(path)
                && let Ok(text) = std::fs::read(&path_here)
                && let Some((line, request)) = crate::http::unseparated(&text)
            {
                bail!(
                    "case `{}`: {}:{line}: `{request}` would be sent as a part of the request before it: put a line `###` above it",
                    case.name,
                    path.display()
                );
            }
        }
    }
    Ok(cases)
}

/// The names of the cases that have an input to mutate.
pub(crate) fn mutable(opts: &DiffOptions) -> Result<Vec<String>> {
    let cases = build_cases(opts)?.into_iter();
    let with_input = cases.filter(|c| c.input.is_some() || c.stdin.is_some());
    Ok(with_input.map(|c| clean(&c.name)).collect())
}

/// Where failing generated inputs are kept, inside the project.
pub const FINDINGS: &str = ".riir/findings";

/// Mixed into the seed for the arguments, so that they don't depend on the mutations.
const ARGS_SALT: u64 = 0x0A46_5EED_0FA4_C5E1;

pub(super) struct Fuzzed {
    pub(super) seed: u64,
    pub(super) seeds: usize,
    pub(super) accepted_skipped: usize,
    /// Cases with steps, which are commands and have no input to mutate.
    pub(super) steps_skipped: usize,
    /// How many inputs the user's generator made, when there is one.
    pub(super) generator: Option<FuzzGenerator>,
    /// The generated inputs, which go away with the run.
    pub(super) _scratch: Scratch,
    /// The case to run, the seed case's name, the mutations and the bytes.
    pub(super) cases: Vec<(CaseSpec, String, Vec<String>, Vec<u8>)>,
    /// The arguments made up for each case, when `[diff.fuzz] args` has any.
    pub(super) sets: Vec<Option<ArgSet>>,
    /// How many pairs of listed options there are, and how many ran together in a valid case.
    pub(super) pairs: (usize, usize),
}

impl Fuzzed {
    /// What a case runs with as a shell reads it, and the variables it needs besides: the made-up
    /// arguments that `keep` leaves in (`None`: all), or those of the contract's case.
    pub(super) fn replay(
        &self,
        i: usize,
        keep: Option<&[bool]>,
    ) -> (String, Vec<(String, String)>) {
        match &self.sets[i] {
            Some(set) => {
                let all = set.all();
                (set.line(keep.unwrap_or(&all)), set.base().1.to_vec())
            }
            None => (self.cases[i].0.args.clone(), self.cases[i].0.env.clone()),
        }
    }

    /// The arguments for a report, if there are any.
    pub(super) fn shown_args(&self, i: usize, keep: Option<&[bool]>) -> Option<String> {
        Some(self.replay(i, keep).0).filter(|args| !args.is_empty())
    }

    /// What the contract gave the case, apart from the made-up arguments.
    pub(super) fn own(&self, i: usize) -> (&str, &[(String, String)]) {
        match &self.sets[i] {
            Some(set) => set.base(),
            None => (&self.cases[i].0.args, &self.cases[i].0.env),
        }
    }

    /// All the made-up arguments of a case: what a case that was not shrunk keeps.
    pub(super) fn all(&self, i: usize) -> Vec<bool> {
        self.sets[i].as_ref().map_or_else(Vec::new, ArgSet::all)
    }

    /// What is wrong with the made-up arguments on purpose.
    pub(super) fn invalid_args(&self, i: usize) -> Option<String> {
        self.sets[i].as_ref()?.invalid.map(str::to_string)
    }

    /// The case with only the made-up arguments that `keep` leaves in.
    pub(super) fn with(&self, i: usize, keep: &[bool]) -> CaseSpec {
        let mut case = self.cases[i].0.clone();
        if let Some(set) = &self.sets[i] {
            set.apply(&mut case, keep);
        }
        case
    }

    pub(super) fn args_summary(&self, opts: &DiffOptions) -> Option<FuzzArgs> {
        (!opts.fuzz_args.is_empty()).then(|| FuzzArgs {
            options: opts.fuzz_args.len(),
            cases: self
                .sets
                .iter()
                .flatten()
                .filter(|set| set.len() > 0)
                .count(),
            invalid: self
                .sets
                .iter()
                .flatten()
                .filter(|s| s.invalid.is_some())
                .count(),
            pairs: self.pairs.0,
            pairs_run: self.pairs.1,
            no_input_word: self.sets.iter().flatten().filter(|s| s.no_word).count(),
        })
    }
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
    let steps_skipped = corpus.iter().filter(|c| !c.steps.is_empty()).count();
    let from = opts.fuzz_from.as_ref();
    let picked = |c: &&CaseSpec| from.is_none_or(|f| f.contains(&clean(&c.name)));
    for case in corpus.iter().filter(picked) {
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
    let from_generator = opts.fuzz_generator.as_ref().map_or(0, |_| {
        // Half and half; all of them when there is nothing to mutate.
        if templates.is_empty() {
            opts.fuzz
        } else {
            opts.fuzz / 2
        }
    });
    let mutants = opts.fuzz - from_generator;
    if templates.is_empty() && mutants > 0 {
        bail!(
            "--fuzz mutates corpus files (or the stdin files of cases), and there are none of at most {} KiB{}{}",
            crate::fuzz::MAX_SEED / 1024,
            if opts.select.cases.is_empty() {
                ""
            } else {
                " among those `--case` picks: name one that reads a file"
            },
            if accepted_skipped > 0 {
                " outside the [[diff.accept]] entries"
            } else {
                ""
            }
        );
    }
    // What each generated input is made of: the template it takes its arguments from, how it was
    // made, and its bytes.
    let mut inputs: Vec<(Option<usize>, Vec<String>, Vec<u8>)> = Vec::new();
    let mut seen: HashSet<Vec<u8>> = contents.iter().cloned().collect();
    for m in crate::fuzz::generate(&contents, mutants, seed) {
        seen.insert(m.data.clone());
        let ops = m.ops.iter().map(|o| o.to_string()).collect();
        inputs.push((Some(m.from), ops, m.data));
    }
    let mutated = inputs.len();
    if let Some(command) = &opts.fuzz_generator {
        let made = generator::run(command, from_generator, seed, opts, &mut seen)?;
        let mut pick = crate::fuzz::Rng::new(seed ^ ARGS_SALT ^ 1);
        for data in made {
            let from = (!templates.is_empty()).then(|| pick.below(templates.len()));
            inputs.push((from, vec!["made by the generator".to_string()], data));
        }
    }
    let by_generator = inputs.len() - mutated;
    let scratch = fresh_temp_dir()?;
    let mut cases = Vec::new();
    let mut sets = Vec::new();
    let mut pairs = fuzz_args::Pairs::new(opts.fuzz_args.len(), inputs.len());
    // Apart from the mutations' generator: without `[diff.fuzz] args`, nothing changes.
    let mut args_rng = crate::fuzz::Rng::new(seed ^ ARGS_SALT);
    let plain = CaseSpec {
        name: "generator".to_string(),
        input: Some(PathBuf::new()),
        ..CaseSpec::default()
    };
    for (i, (from, ops, data)) in inputs.into_iter().enumerate() {
        let template = from.map_or(&plain, |k| templates[k]);
        let source = template.input.as_ref().or(template.stdin.as_ref());
        let source = source.filter(|p| !p.as_os_str().is_empty());
        let file = scratch
            .0
            .join(fuzz_file_name(seed, i, source.map(PathBuf::as_path)));
        std::fs::write(&file, &data).with_context(|| format!("cannot write {}", file.display()))?;
        let mut spec = template.clone();
        spec.name = format!("fuzz:{seed}:{i}");
        if spec.input.is_some() {
            spec.input = Some(file);
        } else {
            spec.stdin = Some(file);
        }
        let set = (!opts.fuzz_args.is_empty()).then(|| {
            let words = fuzz_args::input_words(&opts.fuzz_args, &data);
            let set = fuzz_args::pick(
                &opts.fuzz_args,
                (&template.args, &template.env),
                &words,
                &mut pairs,
                &mut args_rng,
            );
            set.apply(&mut spec, &set.all());
            set
        });
        sets.push(set);
        cases.push((spec, template.name.clone(), ops, data));
    }
    Ok(Fuzzed {
        seed,
        seeds: templates.len(),
        accepted_skipped,
        steps_skipped,
        generator: opts.fuzz_generator.as_ref().map(|_| FuzzGenerator {
            inputs: by_generator,
            mutated,
            asked: (by_generator < from_generator).then_some(from_generator),
        }),
        _scratch: scratch,
        cases,
        sets,
        pairs: pairs.counts(),
    })
}

/// `fuzz-<seed>-<n>`, with the seed file's extension: some programs look at it.
pub(super) fn fuzz_file_name(seed: u64, i: usize, source: Option<&Path>) -> String {
    match source.and_then(Path::extension) {
        Some(ext) => format!("fuzz-{seed}-{i}.{}", ext.to_string_lossy()),
        None => format!("fuzz-{seed}-{i}"),
    }
}

/// Where a failing generated input is kept, from where the commands run.
pub(super) fn finding_path(seed: u64, i: usize, spec: &CaseSpec) -> PathBuf {
    let source = spec.input.as_deref().or(spec.stdin.as_deref());
    Path::new(FINDINGS).join(fuzz_file_name(seed, i, source))
}

/// Where the case that replays a finding is kept, next to it.
pub(super) fn replay_path(finding: &Path) -> PathBuf {
    let mut name = finding.as_os_str().to_os_string();
    name.push(".case.toml");
    PathBuf::from(name)
}

/// Write a file in one step: it is replaced while an input shrinks, and the user can interrupt
/// that at any time.
pub(super) fn write_whole(full: &Path, data: &[u8]) -> Option<()> {
    std::fs::create_dir_all(full.parent()?).ok()?;
    let part = full.with_file_name(format!(".{}.part", full.file_name()?.to_string_lossy()));
    std::fs::write(&part, data).ok()?;
    std::fs::rename(&part, full).ok()
}

/// Keep a failing generated input. Returns its path as reported, or `None` if it can't be written.
/// With arguments or variables of its own, a `[[diff.case]]` goes next to it: the same input under
/// other arguments may not fail, so the finding is both.
pub(super) fn save_finding(
    opts: &DiffOptions,
    seed: u64,
    i: usize,
    spec: &CaseSpec,
    data: &[u8],
    replay: (&str, &[(String, String)]),
) -> Option<String> {
    let rel = finding_path(seed, i, spec);
    let dir = opts.dir.as_deref();
    write_whole(&at(dir, &rel), data)?;
    let (args, env) = replay;
    let prepared = spec.fixture.is_some() || spec.before.is_some();
    if !args.is_empty() || !env.is_empty() || !spec.unset.is_empty() || prepared {
        let path = rel.display().to_string().replace('\\', "/");
        let text = fuzz_args::case_toml(spec, &spec.name, &path, args, env);
        write_whole(&at(dir, &replay_path(&rel)), text.as_bytes())?;
    }
    Some(rel.display().to_string())
}
