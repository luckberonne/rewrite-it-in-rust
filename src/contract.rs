//! `riir.toml`: the parity contract that `cargo riir diff` runs when no commands are given.
//!
//! ```toml
//! [diff]
//! old = "python3 legacy/tool.py {}"
//! new = "./target/release/tool {}"
//! old_recorded = "tests/original.jsonl"  # optional: compare with what `old` answered when
//!                                    # `cargo riir diff --save-old` recorded it, and don't run it
//! old_sources = ["legacy"]           # optional: a recording made before these changed is an error
//! inputs = ["tests/parity"]          # one case per file
//! clean_env = true                   # optional: the same environment on every machine
//! cwd = "fresh"                     # optional: every run starts in a new, empty directory, compared
//!                                    # afterwards; {root} is the project in the commands
//! fixture = "tests/repo"             # optional: copied into each of those first, never modified
//! before = "git init -q"            # optional: prepares each of those, not timed; a failure is an error
//! known = "riir-known.toml"          # optional: cases that fail for now (this is the default)
//! serial = true                      # optional: never run two cases at the same time
//! help = "--help"                    # optional, for `cargo riir options`: or { old = "-h", new = "--help" }
//! timeout_factor = 10                # optional: the port gets 10 times the original's time
//! stderr = "strict"                  # "warn" (default) reports a difference, "ignore" allows it
//! float_tolerance = 1e-9             # optional
//! replace = [{ pattern = '\d+ ms', with = "<time>" }]
//!
//! [[diff.replace]]                   # the same, for some cases or outputs, or keeping ids apart
//! pattern = 'id-\d+'
//! with = "<id>"                      # `numbered`: <id-1>, <id-2> by order of appearance in the case
//! case = "tests/parity/api"          # optional, as in [[diff.compare]]
//! output = "stdout"                  # optional
//! numbered = true                    # optional
//!
//! [diff.env]                         # variables for every case
//! TZ = "America/Argentina/Buenos_Aires"
//!
//! [diff.files]                       # besides what they write in {out}
//! compare = ["report.html"]          # written where the commands run
//! ignore = ["*.log"]                 # .gitignore patterns
//!
//! [[diff.compare]]                   # outputs that are not compared byte for byte
//! case = "tests/parity/api"          # optional: a case, a directory or a pattern
//! output = "stdout"                  # optional: stdout, stderr or a file, such as "{out}/*.json"
//! as = "json"                        # or "sorted-lines", or "text": byte for byte
//! ignore = ["$.generated_at"]        # values that may differ
//! unordered = ["$.items[*].tags"]    # lists in any order
//! float_tolerance = 1e-6             # instead of the one for all outputs
//!
//! [[diff.case]]                      # cases with their own arguments, stdin or environment
//! name = "usage"
//! args = "--help"
//! env = { NO_COLOR = "1" }           # optional: besides the ones of every case
//! unset = ["HOME"]                   # optional: variables this case runs without
//! steps = ["add x", "list"]          # optional: commands run one after another in the same directory
//! timeout = 60                       # optional: seconds, for this case only
//! serial = true                      # optional: don't run it with other cases (see --jobs)
//!
//! [diff.fuzz]                        # what `--fuzz` makes besides mutated files
//! args = [["-l"], ["--max", "{number}"]]  # options to combine; {number} and {word} take edge values
//! generator = "python3 gen.py"       # prints one input for the seed in RIIR_SEED; half of --fuzz
//!
//! [diff.fuzz]                        # what `--fuzz` makes besides mutated files
//! args = [["-l"], ["--max", "{number}"]]  # options to combine; {number} and {word} take edge values
//! generator = "python3 gen.py"       # prints one input for the seed in RIIR_SEED; half of --fuzz
//!
//! [[diff.accept]]                    # differences kept on purpose, always shown
//! case = "tests/parity/legacy-bug.txt"
//! reason = "the original double-counts hyphens; fixed on purpose"
//! difference = "0b5c1f2e9a7d4c33"   # optional: only this difference, as the report prints it
//! ```

use crate::diff::{
    Accept, Broken, CaseSpec, CompareAs, DiffOptions, FileRules, Format, Help, Ignore, Known,
    KnownList, Mask, Scope, Selection, Update, check_options, is_fingerprint,
};
use anyhow::{Context, Result, bail};
use regex::bytes::Regex;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const FILE: &str = "riir.toml";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct File {
    pub(crate) diff: Section,
    /// What `cargo riir gate` needs to know that the contract's commands do not say.
    #[serde(default)]
    pub(crate) gate: GateKeys,
}

/// `[gate]`: the original's folder, its tests, and the checks that do not apply to this project.
#[derive(Deserialize, Default, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct GateKeys {
    /// The original program, for `audit --original`.
    pub(crate) original: Option<PathBuf>,
    /// Checks that cannot apply, each with the reason. They show in the verdict as `n/a`.
    #[serde(default)]
    pub(crate) skip: Vec<GateSkip>,
    /// The original's own test suite, run against the port (pytest, jest, TAP, ctest): a shell
    /// command in the project folder. The gate fails when one fails, is skipped, or none runs.
    pub(crate) original_tests: Option<String>,
    /// How many tests that suite has: fewer running than this fails.
    pub(crate) original_tests_count: Option<usize>,
    /// How many of them the suite itself marks as expected to fail (pytest `xfail`, TAP `# TODO`).
    /// Without it one that fails as expected fails the gate.
    pub(crate) original_tests_expected_failures: Option<usize>,
    /// Programs that the original starts and the port may start too, such as `git`.
    #[serde(default)]
    pub(crate) runs: Vec<String>,
    /// When the ports are connected to the program. The person says it, once for the project.
    pub(crate) connect: Option<Connect>,
    /// The image where every `gate` runs, without network (`gate --container`).
    pub(crate) container: Option<String>,
    /// Cargo features that `gate` builds, lints and tests with, besides the default ones.
    #[serde(default)]
    pub(crate) features: Vec<String>,
}

/// With `each`, `gate --unit` fails a unit the program does not use; with `end`, it says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Connect {
    Each,
    End,
}

/// `[gate] container` of the contract in `dir`, if there is one that can be read.
pub fn container(dir: &Path) -> Option<String> {
    let text = std::fs::read_to_string(dir.join(FILE)).ok()?;
    raw(&text).ok()?.gate.container
}

/// `[gate] connect` of the contract in `dir`, if there is one that can be read.
pub fn connect(dir: &Path) -> Option<Connect> {
    let text = std::fs::read_to_string(dir.join(FILE)).ok()?;
    raw(&text).ok()?.gate.connect
}

#[derive(Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub(crate) struct GateSkip {
    pub(crate) check: String,
    pub(crate) reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Section {
    pub(crate) old: Option<String>,
    pub(crate) new: Option<String>,
    pub(crate) old_recorded: Option<PathBuf>,
    #[serde(default)]
    pub(crate) old_sources: Vec<PathBuf>,
    #[serde(default)]
    pub(crate) inputs: Vec<PathBuf>,
    #[serde(default)]
    pub(crate) env: BTreeMap<String, String>,
    #[serde(default)]
    pub(crate) clean_env: bool,
    #[serde(default)]
    pub(crate) compare_stderr: bool,
    pub(crate) stderr: Option<Stderr>,
    #[serde(default)]
    pub(crate) ignore_trailing_whitespace: bool,
    #[serde(default)]
    pub(crate) ignore_crlf: bool,
    pub(crate) timeout: Option<f64>,
    pub(crate) timeout_factor: Option<f64>,
    pub(crate) runs: Option<usize>,
    /// Never run two cases at the same time (`--jobs` then changes nothing).
    #[serde(default)]
    pub(crate) serial: bool,
    /// Where the commands start: `fresh` is a new, empty directory for every run.
    pub(crate) cwd: Option<Cwd>,
    /// Copied into each of those directories first.
    pub(crate) fixture: Option<PathBuf>,
    /// Run in the directory of each run before the program; needs `cwd = "fresh"`.
    pub(crate) before: Option<String>,
    pub(crate) float_tolerance: Option<f64>,
    #[serde(default)]
    pub(crate) replace: Vec<Replace>,
    #[serde(default)]
    pub(crate) compare: Vec<Compare>,
    #[serde(default)]
    pub(crate) files: Files,
    #[serde(default, rename = "case")]
    pub(crate) cases: Vec<Case>,
    #[serde(default)]
    pub(crate) fuzz: FuzzKeys,
    #[serde(default)]
    pub(crate) accept: Vec<AcceptEntry>,
    /// Texts that the stderr of the original has when what looks like it dying is how it answers.
    /// Only `diff --self-check` reads it: nothing is compared differently.
    #[serde(default)]
    pub(crate) expected_crashes: Vec<String>,
    /// `["closed", "full"]`: also see what the port does when nobody reads its output, and on a full disk.
    #[serde(default)]
    pub(crate) broken_output: Vec<Broken>,
    pub(crate) known: Option<PathBuf>,
    pub(crate) help: Option<HelpKeys>,
}

/// How to ask for the options: one word for both programs, or one for each.
#[derive(Deserialize)]
#[serde(untagged)]
pub(crate) enum HelpKeys {
    Both(String),
    Each { old: String, new: String },
}

impl HelpKeys {
    fn read(self) -> Result<Help> {
        let (old, new) = match self {
            HelpKeys::Both(both) => (both.clone(), both),
            HelpKeys::Each { old, new } => (old, new),
        };
        for (who, flag) in [("old", &old), ("new", &new)] {
            if flag.trim().is_empty() {
                bail!("[diff] help: the option for `{who}` is empty; it is such as \"--help\"");
            }
        }
        Ok(Help { old, new })
    }
}

/// Where the commands of a run start.
#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Cwd {
    /// A new, empty directory for every run of every program.
    Fresh,
}

/// What to do when stderr differs. `Strict` is `compare_stderr = true` by another name.
#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Stderr {
    /// It may differ.
    Ignore,
    /// The report says so. The default.
    Warn,
    /// The case fails.
    Strict,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Replace {
    pub(crate) pattern: String,
    pub(crate) with: String,
    /// The cases and outputs it covers, as in `[[diff.compare]]`. Without them: all.
    pub(crate) case: Option<String>,
    pub(crate) output: Option<String>,
    /// Each distinct match becomes `with` and a number, by order of appearance in the case.
    #[serde(default)]
    pub(crate) numbered: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Compare {
    pub(crate) case: Option<String>,
    pub(crate) output: Option<String>,
    #[serde(rename = "as")]
    pub(crate) format: As,
    #[serde(default)]
    pub(crate) ignore: Vec<String>,
    #[serde(default)]
    pub(crate) unordered: Vec<String>,
    pub(crate) float_tolerance: Option<f64>,
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum As {
    Json,
    SortedLines,
    Text,
}

impl Compare {
    fn read(self) -> Result<CompareAs> {
        let format = match self.format {
            As::Json => Format::Json,
            As::SortedLines => Format::SortedLines,
            As::Text => Format::Text,
        };
        let mut entry = CompareAs::new(format, self.case.as_deref(), self.output.as_deref())?
            .paths(&self.ignore, &self.unordered)?;
        entry.float_tolerance = self.float_tolerance.map(tolerance).transpose()?;
        Ok(entry)
    }
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct Files {
    #[serde(default)]
    pub(crate) compare: Vec<PathBuf>,
    #[serde(default)]
    pub(crate) ignore: Vec<String>,
    #[serde(default)]
    pub(crate) ignore_permissions: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Case {
    pub(crate) name: String,
    #[serde(default)]
    pub(crate) args: String,
    pub(crate) input: Option<PathBuf>,
    pub(crate) stdin: Option<PathBuf>,
    #[serde(default)]
    pub(crate) env: BTreeMap<String, String>,
    /// Variables it runs without: an empty one is not the same as none.
    #[serde(default)]
    pub(crate) unset: Vec<String>,
    pub(crate) timeout: Option<f64>,
    /// Instead of the `fixture` of `[diff]`.
    pub(crate) fixture: Option<PathBuf>,
    /// Instead of the `before` of `[diff]`; empty: none.
    pub(crate) before: Option<String>,
    /// Arguments of commands that run one after the other in the same directory.
    #[serde(default)]
    pub(crate) steps: Vec<String>,
    /// Shares something with other cases that the contract can't tell: runs alone.
    #[serde(default)]
    pub(crate) serial: bool,
}

/// What `--fuzz` makes besides mutated files.
#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
pub(crate) struct FuzzKeys {
    /// Options to combine in generated cases, each one a list of words: `["--max", "{number}"]`.
    #[serde(default)]
    pub(crate) args: Vec<Vec<String>>,
    /// A program that prints one input for the seed in `RIIR_SEED`.
    pub(crate) generator: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AcceptEntry {
    pub(crate) case: String,
    pub(crate) reason: String,
    pub(crate) difference: Option<String>,
}

/// What to say of a contract with which the gate's `audit` cannot look: it names no original.
pub(crate) fn no_original(path: &Path) -> Option<String> {
    let file = raw(&std::fs::read_to_string(path).ok()?).ok()?;
    let skipped = file.gate.skip.iter().any(|s| s.check == "audit");
    (file.gate.original.is_none() && !skipped).then(|| {
        format!(
            "{FILE} has no `original` in [gate]: the gate's audit fails without it. Add the original's file or folder before the cases are pinned (or give the gate --original)"
        )
    })
}

/// The files or folders of the original, from the folder of the contract: `original` in `[gate]`,
/// or else `old_sources` in `[diff]`.
pub fn original(path: &Path) -> Result<Vec<PathBuf>> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let file = raw(&text)?;
    Ok(match file.gate.original {
        Some(original) => vec![original],
        None => file.diff.old_sources,
    })
}

/// Read a contract. Commands run, and relative paths start, in the file's directory.
pub fn load(path: &Path) -> Result<DiffOptions> {
    let text =
        std::fs::read_to_string(path).with_context(|| format!("cannot read {}", path.display()))?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // Not `canonicalize`: on Windows it returns `\\?\C:\…`, which cmd rejects as a directory
    // to run in, falling back to C:\Windows.
    let dir =
        std::path::absolute(parent).with_context(|| format!("cannot open {}", parent.display()))?;
    parse(&text, dir).with_context(|| format!("in {}", path.display()))
}

/// The contract as written, for what compares two versions of it (`cargo riir guard`).
pub(crate) fn raw(text: &str) -> Result<File> {
    Ok(toml::from_str(text)?)
}

pub fn parse(text: &str, dir: PathBuf) -> Result<DiffOptions> {
    let file: File = toml::from_str(text)?;
    let d = file.diff;
    if d.compare_stderr && d.stderr.is_some_and(|s| s != Stderr::Strict) {
        bail!("compare_stderr = true contradicts the value of stderr: keep one of the two");
    }
    if d.expected_crashes.iter().any(|e| e.trim().is_empty()) {
        bail!(
            "[diff] expected_crashes: an empty text is in every stderr; write what the crash says"
        );
    }
    let mut opts = DiffOptions {
        old: d.old.unwrap_or_default(),
        new: d.new.unwrap_or_default(),
        old_recorded: d.old_recorded,
        old_sources: d.old_sources,
        inputs: d.inputs,
        env: d.env.into_iter().collect(),
        clean_env: d.clean_env,
        compare_stderr: d.compare_stderr || d.stderr == Some(Stderr::Strict),
        expected_crashes: d.expected_crashes,
        broken_output: d.broken_output,
        ignore_stderr: d.stderr == Some(Stderr::Ignore),
        ignore_trailing_whitespace: d.ignore_trailing_whitespace,
        ignore_crlf: d.ignore_crlf,
        serial: d.serial,
        fresh: d.cwd == Some(Cwd::Fresh),
        fixture: d.fixture,
        before: d.before,
        known: Known {
            file: d.known.map(|k| dir.join(k)),
            ..Known::default()
        },
        dir: Some(dir),
        files: FileRules {
            compare: d.files.compare,
            ignore: d
                .files
                .ignore
                .iter()
                .map(|p| Ignore::new(p).context("[diff.files]"))
                .collect::<Result<_>>()?,
            ignore_permissions: d.files.ignore_permissions,
        },
        ..DiffOptions::default()
    };
    if let Some(t) = d.timeout {
        opts.timeout = positive_seconds(t)?;
    }
    if let Some(factor) = d.timeout_factor {
        if !factor.is_finite() || factor < 1.0 {
            bail!("timeout_factor must be a number ≥ 1: how many times the original's time");
        }
        opts.timeout_factor = Some(factor);
    }
    if let Some(runs) = d.runs {
        opts.runs = runs;
    }
    opts.float_tolerance = d.float_tolerance.map(tolerance).transpose()?;
    for (i, c) in d.compare.into_iter().enumerate() {
        let entry = c.read();
        opts.compare
            .push(entry.with_context(|| format!("[[diff.compare]] number {}", i + 1))?);
    }
    for r in d.replace {
        let pattern = Regex::new(&r.pattern)
            .with_context(|| format!("invalid replace pattern `{}`", r.pattern))?;
        if r.numbered && r.with.contains('$') {
            bail!(
                "replace `{}` is numbered: `with` is a name (`<id>` gives `<id-1>`), and `$` has no group to bring back",
                r.pattern
            );
        }
        let scope = Scope::new(r.case.as_deref(), r.output.as_deref())
            .with_context(|| format!("replace `{}`", r.pattern))?;
        let mask = Mask::new(pattern, r.with).within(scope);
        opts.replace
            .push(if r.numbered { mask.numbered() } else { mask });
    }
    check_options(&d.fuzz.args)?;
    opts.fuzz_args = d.fuzz.args;
    opts.help = d.help.map(HelpKeys::read).transpose()?;
    if d.fuzz
        .generator
        .as_deref()
        .is_some_and(|g| g.trim().is_empty())
    {
        bail!("[diff.fuzz] generator is empty: give the command that prints an input");
    }
    opts.fuzz_generator = d.fuzz.generator;
    for c in d.cases {
        let timeout = c
            .timeout
            .map(positive_seconds)
            .transpose()
            .with_context(|| format!("case `{}`", c.name))?;
        for name in &c.unset {
            if name.is_empty() || name.contains(['=', '\0']) {
                bail!(
                    "case `{}`: `{name}` in `unset` is not the name of a variable",
                    c.name
                );
            }
            if c.env.contains_key(name) {
                bail!(
                    "case `{}` both sets and unsets {name}: keep one of the two",
                    c.name
                );
            }
        }
        opts.cases.push(CaseSpec {
            name: c.name,
            args: c.args,
            input: c.input,
            stdin: c.stdin,
            env: c.env.into_iter().collect(),
            unset: c.unset,
            timeout,
            serial: c.serial,
            fixture: c.fixture,
            before: c.before,
            steps: c.steps,
        });
    }
    for a in d.accept {
        if a.reason.trim().is_empty() {
            bail!("accept `{}` needs a reason", a.case);
        }
        if a.difference.as_deref().is_some_and(|d| !is_fingerprint(d)) {
            bail!(
                "accept `{}`: `difference` takes the 16 characters the report prints for that case",
                a.case
            );
        }
        opts.accept.push(Accept {
            case: a.case,
            reason: a.reason,
            difference: a.difference,
        });
    }
    Ok(opts)
}

fn tolerance(t: f64) -> Result<f64> {
    if !t.is_finite() || t < 0.0 {
        bail!("float_tolerance must be a number ≥ 0");
    }
    Ok(t)
}

/// What `cargo riir diff` (or the MCP `diff` tool) was given on top of a contract.
#[derive(Debug, Clone, Default)]
pub struct Overrides {
    pub old: Option<String>,
    pub new: Option<String>,
    /// Compare with this recording (`--old-recorded`). A relative path starts at the current directory.
    pub old_recorded: Option<PathBuf>,
    /// Run the original even if the contract has a recording of it (`--run-old`).
    pub run_old: bool,
    /// Only the original will run (`--save-old`, `--self-check`): the port may not exist yet.
    pub save_old: bool,
    /// Replace the contract's inputs. Relative paths start at the current directory.
    pub inputs: Vec<PathBuf>,
    /// The contract to read. Default: ./riir.toml, when `old` or `new` is missing.
    pub config: Option<PathBuf>,
    pub compare_stderr: bool,
    pub ignore_trailing_whitespace: bool,
    pub ignore_crlf: bool,
    pub timeout: Option<f64>,
    pub runs: Option<usize>,
    /// Cases that run at the same time (`--jobs`). Default: one.
    pub jobs: Option<usize>,
    /// Generated cases to add (`--fuzz`), and their seed.
    pub fuzz: usize,
    pub seed: Option<u64>,
    /// Save every failing generated input as it was made.
    pub no_shrink: bool,
    /// The part of the contract to run (`--case`, `--failed`, `--fail-fast`).
    pub select: Selection,
    /// Also try the port with its output broken (`--broken-output`).
    pub broken_output: bool,
    /// The list of cases that fail for now. Default: the contract's.
    pub known: Option<PathBuf>,
    pub update_known: Option<Update>,
}

/// The options a diff runs with: the contract, if any, with the overrides on top.
pub fn resolve(mut o: Overrides) -> Result<DiffOptions> {
    let config = o.config.take().or_else(|| {
        (o.old.is_none() || o.new.is_none())
            .then(|| PathBuf::from(FILE))
            .filter(|p| p.is_file())
    });
    let mut opts = match &config {
        Some(path) => load(path)?,
        None => DiffOptions::default(),
    };
    note_replaced(&mut opts, &o, config.is_some());
    // With both commands given, `riir.toml` is not read at all: its cases, env and rules are gone.
    if config.is_none() && o.old.is_some() && o.new.is_some() && Path::new(FILE).is_file() {
        opts.replaced.extend(["old", "new", "riir.toml (not read)"]);
    }
    // The contract's paths start at its directory; the command line's at ours.
    let absolute = |p: &PathBuf| std::path::absolute(p).unwrap_or_else(|_| p.clone());
    if let Some(path) = &o.old_recorded {
        opts.old_recorded = Some(absolute(path));
    } else if o.run_old || o.save_old || o.old.is_some() {
        // Whoever gives a command wants it to run.
        opts.old_recorded = None;
    }
    opts.old = o.old.unwrap_or(opts.old);
    opts.new = o.new.unwrap_or(opts.new);
    let init = if config.is_none() {
        " (`cargo riir init <the original program>` writes one)"
    } else {
        ""
    };
    if opts.old.is_empty() && opts.old_recorded.is_none() && (o.save_old || o.run_old) {
        bail!("there is no original to run: give --old, or put it in a {FILE}{init}");
    }
    let has_old = !opts.old.is_empty() || opts.old_recorded.is_some();
    if !has_old || (opts.new.is_empty() && !o.save_old) {
        bail!("give --old and --new (and --inputs), or put them in a {FILE}{init}");
    }
    if !o.inputs.is_empty() {
        opts.inputs = o.inputs.iter().map(absolute).collect();
    }
    if opts.dir.is_none() && (o.save_old || opts.old_recorded.is_some()) {
        // So that cases are called `tests/a.txt` in a recording, and not after a directory that
        // only this machine has.
        opts.dir = Some(std::env::current_dir().context("cannot tell the current directory")?);
    }
    opts.compare_stderr |= o.compare_stderr;
    opts.ignore_trailing_whitespace |= o.ignore_trailing_whitespace;
    opts.ignore_crlf |= o.ignore_crlf;
    if let Some(t) = o.timeout {
        opts.timeout = positive_seconds(t).context("--timeout")?;
    }
    if let Some(runs) = o.runs {
        opts.runs = runs;
    }
    if let Some(jobs) = o.jobs {
        if jobs == 0 {
            bail!("--jobs takes a number of cases to run at the same time, 1 or more");
        }
        opts.jobs = jobs;
    }
    if o.broken_output {
        opts.broken_output = Broken::ALL.to_vec();
    }
    opts.fuzz = o.fuzz;
    opts.seed = o.seed;
    opts.shrink = !o.no_shrink;
    if o.select.failed && o.fuzz > 0 {
        bail!("--failed runs cases that failed before, and --fuzz makes new ones: use one of them");
    }
    opts.select = o.select;
    opts.known.update = o.update_known;
    opts.known.other_inputs = !o.inputs.is_empty();
    find_known(&mut opts.known, o.known, config.as_deref())?;
    Ok(opts)
}

/// Record what the command line replaces of the contract, so that the report and the history say
/// the run is not the contract as written. Without a contract, the command line is all there is.
fn note_replaced(opts: &mut DiffOptions, o: &Overrides, has_contract: bool) {
    if !has_contract {
        return;
    }
    let old = !opts.old.is_empty() || opts.old_recorded.is_some();
    if old && (o.old.is_some() || o.old_recorded.is_some()) {
        opts.replaced.push("old");
    }
    if !opts.new.is_empty() && o.new.is_some() {
        opts.replaced.push("new");
    }
    if !opts.inputs.is_empty() && !o.inputs.is_empty() {
        opts.replaced.push("inputs");
    }
    if o.ignore_trailing_whitespace && !opts.ignore_trailing_whitespace {
        opts.replaced.push("ignore_trailing_whitespace");
    }
    if o.ignore_crlf && !opts.ignore_crlf {
        opts.replaced.push("ignore_crlf");
    }
    // Fewer runs see less of a program that does not always answer the same.
    if o.runs.is_some_and(|runs| runs < opts.runs) {
        opts.replaced.push("runs");
    }
}

/// Read the list of known failures: the one of `--known`, the one the contract names, or the file
/// next to the contract, `riir-known.toml` for `riir.toml`, if it is there.
fn find_known(known: &mut Known, flag: Option<PathBuf>, config: Option<&Path>) -> Result<()> {
    let named = match flag {
        Some(path) => Some(std::path::absolute(&path).unwrap_or(path)),
        None => known.file.take(),
    };
    let default = || {
        let config = config?;
        let mut name = config.file_stem()?.to_os_string();
        name.push("-known.toml");
        let path = config.with_file_name(name);
        Some(std::path::absolute(&path).unwrap_or(path))
    };
    let must_exist = named.is_some();
    let Some(path) = named.or_else(default) else {
        if known.update.is_some() {
            bail!(
                "say where the list of known failures goes: --known FILE (without a {FILE} there is no default)"
            );
        }
        return Ok(());
    };
    known.list = KnownList::read(&path)?;
    // A name with a typo would turn every known failure into a new one, or hide that there are any.
    if known.list.is_none()
        && (known.update == Some(Update::Shrink) || must_exist && known.update.is_none())
    {
        bail!(
            "there is no {}: write it with --update-known --allow-new",
            path.display()
        );
    }
    known.file = Some(path);
    Ok(())
}

pub fn positive_seconds(seconds: f64) -> Result<Duration> {
    match Duration::try_from_secs_f64(seconds) {
        Ok(t) if !t.is_zero() => Ok(t),
        _ => bail!("timeout must be a positive number of seconds"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzz_generator_is_a_command() {
        let opts = parse(
            "[diff]\nold = \"o\"\n[diff.fuzz]\ngenerator = \"python3 gen.py\"\n",
            PathBuf::from("."),
        )
        .unwrap();
        assert_eq!(opts.fuzz_generator.as_deref(), Some("python3 gen.py"));
        let empty = "[diff]\nold = \"o\"\n[diff.fuzz]\ngenerator = \" \"\n";
        assert!(parse(empty, PathBuf::from(".")).is_err());
    }

    #[test]
    fn fuzz_args_are_options_made_of_words() {
        let text =
            |args: &str| format!("[diff]\nold = \"o\"\nnew = \"n\"\n[diff.fuzz]\nargs = {args}\n");
        let opts = parse(
            &text(r#"[["-l"], ["--max", "{number}"]]"#),
            PathBuf::from("."),
        )
        .unwrap();
        assert_eq!(opts.fuzz_args, vec![vec!["-l"], vec!["--max", "{number}"]]);
        assert!(
            parse("[diff]\nold = \"o\"\n", PathBuf::from("."))
                .unwrap()
                .fuzz_args
                .is_empty()
        );
        let err = parse(&text(r#"[["--max", "{numbr}"]]"#), PathBuf::from(".")).unwrap_err();
        assert!(err.to_string().contains("unknown placeholder"), "{err}");
        let err = parse(&text(r#"["-l"]"#), PathBuf::from(".")).unwrap_err();
        assert!(!err.to_string().is_empty());
        let unknown = "[diff]\nold = \"o\"\n[diff.fuzz]\nargz = []\n";
        assert!(parse(unknown, PathBuf::from(".")).is_err());
    }

    #[test]
    fn help_is_one_option_or_one_per_program() {
        let text = |help: &str| format!("[diff]\nold = \"o\"\nnew = \"n\"\nhelp = {help}\n");
        let read = |help: &str| parse(&text(help), PathBuf::from(".")).map(|o| o.help);
        let both = read(r#""--help""#).unwrap().unwrap();
        assert_eq!((both.old.as_str(), both.new.as_str()), ("--help", "--help"));
        let each = read(r#"{ old = "-h", new = "--help" }"#).unwrap().unwrap();
        assert_eq!((each.old.as_str(), each.new.as_str()), ("-h", "--help"));
        assert!(read(r#""  ""#).unwrap_err().to_string().contains("empty"));
        assert!(read(r#"{ old = "-h" }"#).is_err());
        let none = parse("[diff]\nold = \"o\"\n", PathBuf::from(".")).unwrap();
        assert!(none.help.is_none());
    }

    #[test]
    fn reads_every_field() {
        let opts = parse(
            r#"
[diff]
old = "old {}"
new = "new {}"
old_recorded = "tests/original.jsonl"
old_sources = ["legacy"]
inputs = ["tests/parity"]
timeout = 2.5
runs = 1
float_tolerance = 1e-6
replace = [{ pattern = '\d+ms', with = "<ms>" }]
clean_env = true

[diff.env]
TZ = "UTC"

[diff.files]
compare = ["out.json"]
ignore = ["*.log"]
ignore_permissions = true

[[diff.case]]
name = "usage"
args = "--help"
env = { LANG = "C" }

[[diff.accept]]
case = "usage"
reason = "new help text"
"#,
            PathBuf::from("/p"),
        )
        .unwrap();
        assert_eq!(opts.timeout, Duration::from_millis(2500));
        let recorded = Some(PathBuf::from("tests/original.jsonl"));
        assert_eq!(opts.old_recorded, recorded);
        assert_eq!(opts.old_sources, [PathBuf::from("legacy")]);
        assert_eq!((opts.runs, opts.float_tolerance), (1, Some(1e-6)));
        assert_eq!(opts.env, [("TZ".to_string(), "UTC".to_string())]);
        assert!(opts.clean_env);
        assert_eq!(opts.cases[0].env, [("LANG".to_string(), "C".to_string())]);
        assert_eq!(opts.accept[0].reason, "new help text");
        assert_eq!(opts.dir, Some(PathBuf::from("/p")));
        assert_eq!(opts.files.compare, [PathBuf::from("out.json")]);
        assert!(opts.files.ignore.len() == 1 && opts.files.ignore_permissions);
    }

    #[test]
    fn stderr_has_three_levels() {
        let stderr = |toml: &str| {
            let opts = parse(&format!("[diff]\n{toml}\n"), PathBuf::from("/p"))?;
            anyhow::Ok((opts.compare_stderr, opts.ignore_stderr))
        };
        assert_eq!(stderr("").unwrap(), (false, false));
        assert_eq!(stderr("stderr = 'warn'").unwrap(), (false, false));
        assert_eq!(stderr("stderr = 'ignore'").unwrap(), (false, true));
        assert_eq!(stderr("stderr = 'strict'").unwrap(), (true, false));
        assert_eq!(stderr("compare_stderr = true").unwrap(), (true, false));
        assert!(stderr("compare_stderr = true\nstderr = 'ignore'").is_err());
        assert_eq!(
            stderr("compare_stderr = true\nstderr = 'strict'").unwrap(),
            (true, false)
        );
    }

    #[test]
    fn rejects_typos_and_unexplained_accepts() {
        let p = || PathBuf::from("/p");
        assert!(parse("[diff]\nold = 'a'\ninptus = []\n", p()).is_err());
        assert!(parse("[diff]\n[[diff.accept]]\ncase = 'x'\nreason = ' '\n", p()).is_err());
        assert!(parse("[diff]\nreplace = [{ pattern = '(', with = '' }]\n", p()).is_err());
        assert!(parse("[diff]\ntimeout = 0\n", p()).is_err());
        assert!(parse("[diff]\nstderr = 'loud'\n", p()).is_err());
        assert!(parse("[diff]\nfloat_tolerance = -1\n", p()).is_err());
        assert!(parse("[diff]\nfiles = { comapre = ['a'] }\n", p()).is_err());
        assert!(parse("[diff]\nfiles = { ignore = ['!a'] }\n", p()).is_err());
    }

    #[test]
    fn reads_how_to_compare_each_output() {
        let read = |entry: &str| {
            let toml = format!("[diff]\nfloat_tolerance = 0.5\n[[diff.compare]]\n{entry}\n");
            parse(&toml, PathBuf::from("/p"))
        };
        let opts = read(
            "case = 'api'\noutput = 'stdout'\nas = 'json'\nignore = ['$.at']\n\
             unordered = ['$.tags']\nfloat_tolerance = 0",
        )
        .unwrap();
        let tolerance = |case: &str, output: &str| opts.for_case(case).tolerance_for(output);
        assert_eq!(tolerance("api/users.txt", "stdout"), Some(0.0));
        assert_eq!(tolerance("api/users.txt", "stderr"), Some(0.5));
        assert_eq!(tolerance("apis.txt", "stdout"), Some(0.5));
        assert_eq!(opts.compare[0].ignore[0].as_str(), "$.at");
        for wrong in [
            "",
            "as = 'yaml'",
            "as = 'json'\nignores = []",
            "as = 'json'\nignore = ['at']",
            "as = 'json'\nfloat_tolerance = -1",
            "as = 'json'\ncase = ''",
            "as = 'sorted-lines'\nignore = ['$.at']",
            "as = 'text'\nunordered = ['$.at']",
        ] {
            assert!(read(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn fewer_runs_than_the_contract_are_not_the_contract() {
        let given = |runs| Overrides {
            runs: Some(runs),
            ..Overrides::default()
        };
        for (runs, noted) in [(1, true), (3, false), (5, false)] {
            let mut opts = DiffOptions::default();
            note_replaced(&mut opts, &given(runs), true);
            assert_eq!(opts.replaced == ["runs"], noted, "{runs}");
        }
    }
}
