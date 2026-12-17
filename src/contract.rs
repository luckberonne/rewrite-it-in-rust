//! `riir.toml`: the parity contract that `cargo riir diff` runs when no commands are given.
//!
//! ```toml
//! [diff]
//! old = "python3 legacy/tool.py {}"
//! new = "./target/release/tool {}"
//! inputs = ["tests/parity"]          # one case per file
//! float_tolerance = 1e-9             # optional
//! replace = [{ pattern = '\d+ ms', with = "<time>" }]
//!
//! [[diff.case]]                      # cases with their own arguments, stdin or environment
//! name = "usage"
//! args = "--help"
//!
//! [[diff.accept]]                    # differences kept on purpose, always shown
//! case = "tests/parity/legacy-bug.txt"
//! reason = "the original double-counts hyphens; fixed on purpose"
//! ```

use crate::diff::{Accept, CaseSpec, DiffOptions};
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
    compare_stderr: bool,
    #[serde(default)]
    ignore_trailing_whitespace: bool,
    timeout: Option<f64>,
    runs: Option<usize>,
    float_tolerance: Option<f64>,
    #[serde(default)]
    replace: Vec<Replace>,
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
    let dir = std::fs::canonicalize(parent)
        .with_context(|| format!("cannot open {}", parent.display()))?;
    parse(&text, dir).with_context(|| format!("in {}", path.display()))
}

pub fn parse(text: &str, dir: PathBuf) -> Result<DiffOptions> {
    let file: File = toml::from_str(text)?;
    let d = file.diff;
    let mut opts = DiffOptions {
        old: d.old.unwrap_or_default(),
        new: d.new.unwrap_or_default(),
        inputs: d.inputs,
        compare_stderr: d.compare_stderr,
        ignore_trailing_whitespace: d.ignore_trailing_whitespace,
        dir: Some(dir),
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
        assert_eq!(opts.cases[0].env, [("LANG".to_string(), "C".to_string())]);
        assert_eq!(opts.accept[0].reason, "new help text");
        assert_eq!(opts.dir, Some(PathBuf::from("/p")));
    }

    #[test]
    fn rejects_typos_and_unexplained_accepts() {
        let p = || PathBuf::from("/p");
        assert!(parse("[diff]\nold = 'a'\ninptus = []\n", p()).is_err());
        assert!(parse("[diff]\n[[diff.accept]]\ncase = 'x'\nreason = ' '\n", p()).is_err());
        assert!(parse("[diff]\nreplace = [{ pattern = '(', with = '' }]\n", p()).is_err());
        assert!(parse("[diff]\ntimeout = 0\n", p()).is_err());
        assert!(parse("[diff]\nfloat_tolerance = -1\n", p()).is_err());
    }
}
