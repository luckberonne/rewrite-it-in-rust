//! What each key of `[diff]` means for the strength of the check.
//!
//! Every table is destructured without `..`: a key added to `riir.toml` does not compile until
//! someone decides here whether changing it can make the check weaker.

use super::Verdict;
use super::base::Source;
use super::tables;
use crate::contract::{Connect, Cwd, GateKeys, Section, Stderr, raw};
use anyhow::{Context, Result};
use std::path::{Path, PathBuf};

const KEY: &str = "[diff]";
/// The defaults of `DiffOptions`, for a key that is not written.
const TIMEOUT: f64 = 10.0;
const RUNS: usize = 3;

pub(super) fn compare(
    source: &Source,
    dir: &Path,
    before: &str,
    now: &str,
    out: &mut Verdict,
) -> Result<()> {
    let (base_file, cur_file) = (
        raw(before).context("in the base contract")?,
        raw(now).context("in the current contract")?,
    );
    gate(&base_file.gate, &cur_file.gate, out);
    super::used::compare(source, dir, &base_file, out)?;
    let base_contract = raw(before).context("in the base contract")?;
    let (base, cur) = (base_file.diff, cur_file.diff);
    section(&base, &cur, out);
    tables::all(&base, &cur, out);
    recording(source, dir, &base, &cur, out)?;
    tables::corpus(source, dir, &base, &cur, out)?;
    tables::known(source, dir, &base, &cur, out)?;
    // Last, so that a file that another rule names is said once.
    super::hidden::compare(source, dir, out)?;
    super::makers::compare(source, dir, &base_contract, out)?;
    super::used::programs(source, dir, &base_contract, out)
}

/// `[gate]`: a check declared not applicable is a check that no longer runs.
fn gate(base: &GateKeys, cur: &GateKeys, out: &mut Verdict) {
    const KEY: &str = "[gate]";
    for skip in cur.skip.iter().filter(|s| !base.skip.contains(s)) {
        out.loosened(
            KEY,
            format!(
                "the `{}` check is now declared not applicable (\"{}\")",
                skip.check, skip.reason
            ),
        );
    }
    let GateKeys {
        original,
        skip: _, // above
        original_tests,
        original_tests_count,
        original_tests_expected_failures,
        runs,
        connect,
        container,
        features,
    } = cur;
    match (&base.container, container) {
        (Some(was), None) => out.loosened(
            KEY,
            format!("`container` is gone, it was \"{was}\": the port can ask other processes"),
        ),
        (Some(was), Some(now)) if was != now => out.loosened(
            KEY,
            format!("`container` is \"{now}\", it was \"{was}\": the original could answer something else there"),
        ),
        _ => {}
    }
    if base.connect == Some(Connect::Each) && *connect != Some(Connect::Each) {
        out.loosened(
            KEY,
            "`connect` was \"each\": a unit the program does not use would pass now".into(),
        );
    }
    for feature in base.features.iter().filter(|f| !features.contains(f)) {
        out.loosened(
            KEY,
            format!(
                "`features` no longer has `{feature}`: its code is not built, linted or tested"
            ),
        );
    }
    for feature in features.iter().filter(|f| !base.features.contains(f)) {
        out.review(
            KEY,
            format!("`features` has `{feature}` now: the gate judges a build with it"),
        );
    }
    if *original != base.original {
        out.review(KEY, "`original` points somewhere else".into());
    }
    match (&base.original_tests, original_tests) {
        (Some(_), None) => out.loosened(
            KEY,
            "the original's own tests are no longer run against the port".into(),
        ),
        (Some(was), Some(now)) if was != now => {
            out.review(KEY, "`original_tests` runs another command".into());
        }
        _ => {}
    }
    match (base.original_tests_count, original_tests_count) {
        (Some(was), Some(now)) if now < &was => out.loosened(
            KEY,
            format!("`original_tests_count` is {now}, it was {was}"),
        ),
        (Some(was), None) => {
            out.loosened(KEY, format!("`original_tests_count` is gone, it was {was}"))
        }
        _ => {}
    }
    let was = base.original_tests_expected_failures.unwrap_or(0);
    let is = original_tests_expected_failures.unwrap_or(0);
    if is > was {
        out.loosened(
            KEY,
            format!("`original_tests_expected_failures` is {is}, it was {was}: more of the original's tests may fail"),
        );
    }
    for program in runs.iter().filter(|p| !base.runs.contains(p)) {
        out.loosened(
            KEY,
            format!("`runs` has `{program}` now: the port may start another program"),
        );
    }
}

/// How much of stderr counts: 0 may differ, 1 is reported, 2 fails the case.
fn stderr_level(compare_stderr: bool, stderr: Option<Stderr>) -> u8 {
    match (compare_stderr, stderr) {
        (true, _) | (_, Some(Stderr::Strict)) => 2,
        (_, Some(Stderr::Ignore)) => 0,
        _ => 1,
    }
}

fn level_name(level: u8) -> &'static str {
    ["ignore", "warn", "strict"][usize::from(level.min(2))]
}

/// The keys of `[diff]` that are one value. The tables are in `tables`.
fn section(base: &Section, cur: &Section, out: &mut Verdict) {
    // Every key is named here, even those that `tables` reads: leaving one out does not compile.
    let Section {
        old,
        new,
        old_recorded: _, // `recording`: the path and what is in the file
        old_sources,
        inputs: _, // `corpus`
        env,
        clean_env,
        compare_stderr,
        stderr,
        expected_crashes,
        broken_output,
        ignore_trailing_whitespace,
        ignore_crlf,
        timeout,
        timeout_factor,
        runs,
        serial: _, // only decides which cases run together
        cwd,
        fixture,
        before,
        float_tolerance,
        replace: _, // `tables::all`
        compare: _, // `tables::all`
        files: _,   // `tables::all`
        cases: _,   // `tables::all`
        fuzz,
        accept: _, // `tables::all`
        known: _,  // `known`
        help: _,   // only read by `cargo riir options`, a report: no verdict depends on it
    } = cur;
    if *old != base.old {
        out.loosened(
            KEY,
            format!(
                "`old` changed: the original now runs `{}` (was `{}`)",
                show(old),
                show(&base.old)
            ),
        );
    }
    if *new != base.new {
        out.review(
            &format!("{KEY} new"),
            format!(
                "the port now runs `{}` (was `{}`)",
                show(new),
                show(&base.new)
            ),
        );
    }
    let gone: Vec<_> = base
        .old_sources
        .iter()
        .filter(|p| !old_sources.contains(p))
        .collect();
    if !gone.is_empty() {
        out.loosened(
            KEY,
            format!("old_sources no longer watches {}", names(&gone)),
        );
    }
    if env != &base.env {
        out.review("[diff.env]", env_change(&base.env, env));
    }
    if base.clean_env && !clean_env {
        out.loosened(
            KEY,
            "clean_env went from true to false: the environment of the machine leaks in".into(),
        );
    }
    let (was, is) = (
        stderr_level(base.compare_stderr, base.stderr),
        stderr_level(*compare_stderr, *stderr),
    );
    if is < was {
        out.loosened(
            KEY,
            format!(
                "stderr level lowered from {} to {}",
                level_name(was),
                level_name(is)
            ),
        );
    }
    for text in expected_crashes
        .iter()
        .filter(|t| !base.expected_crashes.contains(t))
    {
        out.review(
            KEY,
            format!("`expected_crashes` has `{text}` now: `diff --self-check` says nothing of it"),
        );
    }
    for how in &base.broken_output {
        if !broken_output.contains(how) {
            out.loosened(
                KEY,
                format!("`broken_output` no longer tries `{}`", how.name()),
            );
        }
    }
    flag(
        out,
        "ignore_trailing_whitespace",
        base.ignore_trailing_whitespace,
        *ignore_trailing_whitespace,
    );
    flag(out, "ignore_crlf", base.ignore_crlf, *ignore_crlf);
    let (was, is) = (base.timeout.unwrap_or(TIMEOUT), timeout.unwrap_or(TIMEOUT));
    if is > was {
        out.loosened(KEY, format!("timeout raised from {was} s to {is} s"));
    }
    factor(base.timeout_factor, *timeout_factor, out);
    directory(base, (*cwd, fixture), out);
    if before != &base.before {
        out.review("[diff] before", "the command that prepares each run".into());
    }
    let (was, is) = (base.runs.unwrap_or(RUNS), runs.unwrap_or(RUNS));
    if is < was {
        out.loosened(
            KEY,
            format!("runs lowered from {was} to {is}: instability is less likely to show"),
        );
    }
    let (was, is) = (
        base.float_tolerance.unwrap_or(0.0),
        float_tolerance.unwrap_or(0.0),
    );
    if is > was {
        out.loosened(KEY, format!("float_tolerance raised from {was} to {is}"));
    }
    fuzz_args(base, &fuzz.args, out);
    if base.fuzz.generator.is_some() && fuzz.generator.is_none() {
        out.loosened(
            "[diff.fuzz] generator",
            "the generator was removed: --fuzz no longer makes its inputs".into(),
        );
    }
    if let (Some(was), Some(is)) = (&base.fuzz.generator, &fuzz.generator)
        && was != is
    {
        out.review(
            "[diff.fuzz] generator",
            format!("the generator now runs `{is}` (was `{was}`)"),
        );
    }
}

/// `--fuzz` reaches the options the contract lists, and no others: dropping one stops it.
fn fuzz_args(base: &Section, now: &[Vec<String>], out: &mut Verdict) {
    // `{input_word}` is a `{word}` that finds something: swapping them keeps the option.
    let same = |option: &[String]| -> Vec<String> {
        option
            .iter()
            .map(|t| t.replace("{input_word}", "{word}"))
            .collect()
    };
    let now: Vec<Vec<String>> = now.iter().map(|o| same(o)).collect();
    let dropped: Vec<String> = base
        .fuzz
        .args
        .iter()
        .filter(|option| !now.contains(&same(option)))
        .map(|option| format!("`{}`", option.join(" ")))
        .collect();
    if !dropped.is_empty() {
        out.loosened(
            "[diff.fuzz] args",
            format!("--fuzz no longer combines {}", dropped.join(", ")),
        );
    }
}

fn show(command: &Option<String>) -> &str {
    command.as_deref().unwrap_or("")
}

fn names(paths: &[&PathBuf]) -> String {
    let all: Vec<_> = paths.iter().map(|p| format!("`{}`", p.display())).collect();
    all.join(", ")
}

/// A switch that makes the check less strict when it goes on.
fn flag(out: &mut Verdict, name: &str, was: bool, is: bool) {
    if is && !was {
        out.loosened(KEY, format!("{name} turned on"));
    }
}

fn factor(was: Option<f64>, is: Option<f64>, out: &mut Verdict) {
    match (was, is) {
        (None, Some(f)) => out.loosened(
            KEY,
            format!("timeout_factor {f} is new: the port gets more time"),
        ),
        (Some(a), Some(b)) if b > a => {
            out.loosened(KEY, format!("timeout_factor raised from {a} to {b}"))
        }
        (Some(a), None) => out.review(
            KEY,
            format!(
                "timeout_factor {a} was taken out: the port's time limit is the plain timeout now"
            ),
        ),
        _ => {}
    }
}

fn env_change(
    base: &std::collections::BTreeMap<String, String>,
    cur: &std::collections::BTreeMap<String, String>,
) -> String {
    let mut touched: Vec<&str> = cur
        .iter()
        .filter(|(k, v)| base.get(*k) != Some(v))
        .map(|(k, _)| k.as_str())
        .collect();
    touched.extend(
        base.keys()
            .filter(|k| !cur.contains_key(*k))
            .map(String::as_str),
    );
    format!(
        "environment variables {} differ: the programs run in another environment",
        touched.join(", ")
    )
}

/// `old_recorded`: a recording that is new, elsewhere, or not what it was says something else
/// about the original.
fn recording(
    source: &Source,
    dir: &Path,
    base: &Section,
    cur: &Section,
    out: &mut Verdict,
) -> Result<()> {
    const KEY: &str = "[diff] old_recorded";
    let Some(now) = &cur.old_recorded else {
        return Ok(());
    };
    match &base.old_recorded {
        None => out.loosened(
            KEY,
            format!(
                "`{}` is new: the original is no longer run, a file says what it answers",
                now.display()
            ),
        ),
        Some(was) if was != now => out.loosened(
            KEY,
            format!(
                "recording moved from `{}` to `{}`",
                was.display(),
                now.display()
            ),
        ),
        Some(_) => {
            let after = std::fs::read(dir.join(now)).ok();
            match (source.read(now)?, after) {
                (Some(a), Some(b)) if !super::same_content(&a, &b) => {
                    out.loosened(KEY, format!("the recording `{}` changed", now.display()))
                }
                (Some(_), Some(_)) => {}
                (None, _) => out.note(format!(
                    "the base has no copy of `{}`: its content was not compared",
                    now.display()
                )),
                (Some(_), None) => {}
            }
        }
    }
    Ok(())
}

/// Where the commands start, and what is copied there. Going back to the project's own directory
/// stops comparing what the programs write in theirs.
fn directory(base: &Section, (cwd, fixture): (Option<Cwd>, &Option<PathBuf>), out: &mut Verdict) {
    match (base.cwd, cwd) {
        (Some(_), None) => out.loosened(
            KEY,
            "cwd = \"fresh\" was taken out: the programs run in the project again, and what they \
             write in their directory is no longer compared"
                .into(),
        ),
        (None, Some(_)) => out.review(
            KEY,
            "cwd = \"fresh\" is new: every run starts in an empty directory".into(),
        ),
        _ => {}
    }
    if *fixture != base.fixture {
        out.review(
            "[diff] fixture",
            "the directory copied into each run".into(),
        );
    }
}
