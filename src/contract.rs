//! `riir.toml`: the parity contract that `cargo riir diff` runs when no commands are given.
//!
//! ```toml
//! [diff]
//! old = "python3 legacy/tool.py {}"
//! new = "./target/release/tool {}"
//! inputs = ["tests/parity"]          # one case per file
//! clean_env = true                   # optional: the same environment on every machine
//! float_tolerance = 1e-9             # optional
//! replace = [{ pattern = '\d+ ms', with = "<time>" }]
//!
//! [diff.env]                         # variables for every case
//! TZ = "America/Argentina/Buenos_Aires"
//!
//! [diff.files]                       # besides what they write in {out}
//! compare = ["report.html"]          # written where the commands run
//! ignore = ["*.log"]                 # .gitignore patterns
//!
//! [[diff.case]]                      # cases with their own arguments, stdin or environment
//! name = "usage"
//! args = "--help"
//!
//! [[diff.accept]]                    # differences kept on purpose, always shown
//! case = "tests/parity/legacy-bug.txt"
//! reason = "the original double-counts hyphens; fixed on purpose"
//! ```

use crate::diff::{Accept, CaseSpec, DiffOptions, FileRules, Ignore, Selection};
use anyhow::{Context, Result, bail};
use regex::bytes::Regex;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const FILE: &str = "riir.toml";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    diff: Section,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Section {
    old: Option<String>,
    new: Option<String>,
    #[serde(default)]
    inputs: Vec<PathBuf>,
    #[serde(default)]
    env: BTreeMap<String, String>,
    #[serde(default)]
    clean_env: bool,
    #[serde(default)]
    compare_stderr: bool,
    #[serde(default)]
    ignore_trailing_whitespace: bool,
    timeout: Option<f64>,
    runs: Option<usize>,
    float_tolerance: Option<f64>,
    #[serde(default)]
    replace: Vec<Replace>,
    #[serde(default)]
    files: Files,
    #[serde(default, rename = "case")]
    cases: Vec<Case>,
    #[serde(default)]
    accept: Vec<AcceptEntry>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replace {
    pattern: String,
    with: String,
}

#[derive(Deserialize, Default)]
#[serde(deny_unknown_fields)]
struct Files {
    #[serde(default)]
    compare: Vec<PathBuf>,
    #[serde(default)]
    ignore: Vec<String>,
    #[serde(default)]
    ignore_permissions: bool,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Case {
    name: String,
    #[serde(default)]
    args: String,
    input: Option<PathBuf>,
    stdin: Option<PathBuf>,
    #[serde(default)]
    env: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AcceptEntry {
    case: String,
    reason: String,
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

pub fn parse(text: &str, dir: PathBuf) -> Result<DiffOptions> {
    let file: File = toml::from_str(text)?;
    let d = file.diff;
    let mut opts = DiffOptions {
        old: d.old.unwrap_or_default(),
        new: d.new.unwrap_or_default(),
        inputs: d.inputs,
        env: d.env.into_iter().collect(),
        clean_env: d.clean_env,
        compare_stderr: d.compare_stderr,
        ignore_trailing_whitespace: d.ignore_trailing_whitespace,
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
    if let Some(runs) = d.runs {
        opts.runs = runs;
    }
    if let Some(t) = d.float_tolerance {
        if !t.is_finite() || t < 0.0 {
            bail!("float_tolerance must be a number ≥ 0");
        }
        opts.float_tolerance = Some(t);
    }
    for r in d.replace {
        let pattern = Regex::new(&r.pattern)
            .with_context(|| format!("invalid replace pattern `{}`", r.pattern))?;
        opts.replace.push((pattern, r.with));
    }
    opts.cases = d
        .cases
        .into_iter()
        .map(|c| CaseSpec {
            name: c.name,
            args: c.args,
            input: c.input,
            stdin: c.stdin,
            env: c.env.into_iter().collect(),
        })
        .collect();
    for a in d.accept {
        if a.reason.trim().is_empty() {
            bail!("accept `{}` needs a reason", a.case);
        }
        opts.accept.push(Accept {
            case: a.case,
            reason: a.reason,
        });
    }
    Ok(opts)
}

/// What `cargo riir diff` (or the MCP `diff` tool) was given on top of a contract.
#[derive(Debug, Clone, Default)]
pub struct Overrides {
    pub old: Option<String>,
    pub new: Option<String>,
    /// Replace the contract's inputs. Relative paths start at the current directory.
    pub inputs: Vec<PathBuf>,
    /// The contract to read. Default: ./riir.toml, when `old` or `new` is missing.
    pub config: Option<PathBuf>,
    pub compare_stderr: bool,
    pub ignore_trailing_whitespace: bool,
    pub timeout: Option<f64>,
    pub runs: Option<usize>,
    /// Generated cases to add (`--fuzz`), and their seed.
    pub fuzz: usize,
    pub seed: Option<u64>,
    /// The part of the contract to run (`--case`, `--failed`, `--fail-fast`).
    pub select: Selection,
}

/// The options a diff runs with: the contract, if any, with the overrides on top.
pub fn resolve(o: Overrides) -> Result<DiffOptions> {
    let config = o.config.or_else(|| {
        (o.old.is_none() || o.new.is_none())
            .then(|| PathBuf::from(FILE))
            .filter(|p| p.is_file())
    });
    let mut opts = match &config {
        Some(path) => load(path)?,
        None => DiffOptions::default(),
    };
    opts.old = o.old.unwrap_or(opts.old);
    opts.new = o.new.unwrap_or(opts.new);
    if opts.old.is_empty() || opts.new.is_empty() {
        bail!("give --old and --new (and --inputs), or put them in a {FILE}");
    }
    if !o.inputs.is_empty() {
        // The contract's paths start at its directory; the command line's at ours.
        opts.inputs = o
            .inputs
            .iter()
            .map(|p| std::path::absolute(p).unwrap_or_else(|_| p.clone()))
            .collect();
    }
    opts.compare_stderr |= o.compare_stderr;
    opts.ignore_trailing_whitespace |= o.ignore_trailing_whitespace;
    if let Some(t) = o.timeout {
        opts.timeout = positive_seconds(t).context("--timeout")?;
    }
    if let Some(runs) = o.runs {
        opts.runs = runs;
    }
    opts.fuzz = o.fuzz;
    opts.seed = o.seed;
    if o.select.failed && o.fuzz > 0 {
        bail!("--failed runs cases that failed before, and --fuzz makes new ones: use one of them");
    }
    opts.select = o.select;
    Ok(opts)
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
    fn reads_every_field() {
        let opts = parse(
            r#"
[diff]
old = "old {}"
new = "new {}"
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
    fn rejects_typos_and_unexplained_accepts() {
        let p = || PathBuf::from("/p");
        assert!(parse("[diff]\nold = 'a'\ninptus = []\n", p()).is_err());
        assert!(parse("[diff]\n[[diff.accept]]\ncase = 'x'\nreason = ' '\n", p()).is_err());
        assert!(parse("[diff]\nreplace = [{ pattern = '(', with = '' }]\n", p()).is_err());
        assert!(parse("[diff]\ntimeout = 0\n", p()).is_err());
        assert!(parse("[diff]\nfloat_tolerance = -1\n", p()).is_err());
        assert!(parse("[diff]\nfiles = { comapre = ['a'] }\n", p()).is_err());
        assert!(parse("[diff]\nfiles = { ignore = ['!a'] }\n", p()).is_err());
    }
}
