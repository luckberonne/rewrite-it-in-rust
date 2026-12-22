//! `riir.toml`: the parity contract that `cargo riir diff` runs when no commands are given.
//!
//! ```toml
//! [diff]
//! old = "python3 legacy/tool.py {}"
//! new = "./target/release/tool {}"
//! inputs = ["tests/parity"]          # one case per file
//! clean_env = true                   # optional: the same environment on every machine
//! timeout_factor = 10                # optional: the port gets 10 times the original's time
//! stderr = "strict"                  # "warn" (default) reports a difference, "ignore" allows it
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
//! timeout = 60                       # optional: seconds, for this case only
//!
//! [[diff.accept]]                    # differences kept on purpose, always shown
//! case = "tests/parity/legacy-bug.txt"
//! reason = "the original double-counts hyphens; fixed on purpose"
//! difference = "0b5c1f2e9a7d4c33"   # optional: only this difference, as the report prints it
//! ```

use crate::diff::{
    Accept, CaseSpec, CompareAs, DiffOptions, FileRules, Format, Ignore, Selection, is_fingerprint,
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
    stderr: Option<Stderr>,
    #[serde(default)]
    ignore_trailing_whitespace: bool,
    #[serde(default)]
    ignore_crlf: bool,
    timeout: Option<f64>,
    timeout_factor: Option<f64>,
    runs: Option<usize>,
    float_tolerance: Option<f64>,
    #[serde(default)]
    replace: Vec<Replace>,
    #[serde(default)]
    compare: Vec<Compare>,
    #[serde(default)]
    files: Files,
    #[serde(default, rename = "case")]
    cases: Vec<Case>,
    #[serde(default)]
    accept: Vec<AcceptEntry>,
}

/// What to do when stderr differs. `Strict` is `compare_stderr = true` by another name.
#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Stderr {
    /// It may differ.
    Ignore,
    /// The report says so. The default.
    Warn,
    /// The case fails.
    Strict,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Replace {
    pattern: String,
    with: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Compare {
    case: Option<String>,
    output: Option<String>,
    #[serde(rename = "as")]
    format: As,
    #[serde(default)]
    ignore: Vec<String>,
    #[serde(default)]
    unordered: Vec<String>,
    float_tolerance: Option<f64>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum As {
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
    timeout: Option<f64>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct AcceptEntry {
    case: String,
    reason: String,
    difference: Option<String>,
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
    if d.compare_stderr && d.stderr.is_some_and(|s| s != Stderr::Strict) {
        bail!("compare_stderr = true contradicts the value of stderr: keep one of the two");
    }
    let mut opts = DiffOptions {
        old: d.old.unwrap_or_default(),
        new: d.new.unwrap_or_default(),
        inputs: d.inputs,
        env: d.env.into_iter().collect(),
        clean_env: d.clean_env,
        compare_stderr: d.compare_stderr || d.stderr == Some(Stderr::Strict),
        ignore_stderr: d.stderr == Some(Stderr::Ignore),
        ignore_trailing_whitespace: d.ignore_trailing_whitespace,
        ignore_crlf: d.ignore_crlf,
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
        opts.replace.push((pattern, r.with));
    }
    for c in d.cases {
        let timeout = c
            .timeout
            .map(positive_seconds)
            .transpose()
            .with_context(|| format!("case `{}`", c.name))?;
        opts.cases.push(CaseSpec {
            name: c.name,
            args: c.args,
            input: c.input,
            stdin: c.stdin,
            env: c.env.into_iter().collect(),
            timeout,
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
    /// Replace the contract's inputs. Relative paths start at the current directory.
    pub inputs: Vec<PathBuf>,
    /// The contract to read. Default: ./riir.toml, when `old` or `new` is missing.
    pub config: Option<PathBuf>,
    pub compare_stderr: bool,
    pub ignore_trailing_whitespace: bool,
    pub ignore_crlf: bool,
    pub timeout: Option<f64>,
    pub runs: Option<usize>,
    /// Generated cases to add (`--fuzz`), and their seed.
    pub fuzz: usize,
    pub seed: Option<u64>,
    /// Save every failing generated input as it was made.
    pub no_shrink: bool,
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
    opts.ignore_crlf |= o.ignore_crlf;
    if let Some(t) = o.timeout {
        opts.timeout = positive_seconds(t).context("--timeout")?;
    }
    if let Some(runs) = o.runs {
        opts.runs = runs;
    }
    opts.fuzz = o.fuzz;
    opts.seed = o.seed;
    opts.shrink = !o.no_shrink;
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
}
