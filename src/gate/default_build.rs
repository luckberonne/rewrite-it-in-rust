//! With `[gate] features`, `diff` compares the build that has them. `cargo install` ships the other
//! one, so the same cases and generated inputs run with the default build too.

use super::Check;
use super::context::Context;
use super::diff_check::{examples, not_compared, notes, written_not_compared};
use super::features;
use super::project::{build_args, cargo, problems};
use crate::contract::{self, Overrides};
use crate::diff::{self, DiffReport};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// The name `[[gate.skip]]` takes when the unit only exists behind a feature.
const SKIP: &str = "default_build";

const FIX: &str = "make the default build do the same, `cfg!(feature = …)` changes no behaviour; if the unit only exists behind the feature, a person declares `[[gate.skip]] check = \"default_build\"` with the reason, in the commit that pins the cases";

/// `diff` of the featured build, with what the default build does added to it.
pub(super) fn also(ctx: &Context, featured: Check) -> Check {
    if ctx.keys.features.is_empty() {
        return featured;
    }
    if let Some(reason) = ctx.skipped(SKIP) {
        let mut check = featured;
        check.reason = format!(
            "{}; the default build was not compared (declared: {reason})",
            check.reason
        );
        return check;
    }
    // A failure is already the answer, and the fix comes before the other build.
    if featured.status.blocks() {
        return featured;
    }
    let report = compare(ctx);
    match report {
        Ok(report) => verdict(ctx, featured, &report),
        Err(why) => {
            Check::not_checked("diff", format!("the default build was not compared: {why}"))
                .fix(FIX)
                .facts(["the default build was not compared".to_string()])
        }
    }
}

/// Build without the features, run the contract, and put the featured build back: the checks that
/// follow judge what `diff` judged.
fn compare(ctx: &Context) -> Result<DiffReport, String> {
    let with = features::flags(&ctx.keys.features);
    // An output that only the features make would stay, and be judged as the default build's.
    for file in outputs(ctx, &with)? {
        std::fs::remove_file(&file).map_err(|e| format!("{}: {e}", file.display()))?;
    }
    let report = run(ctx);
    let again = build(ctx, &with);
    let report = report?;
    again.map_err(|e| format!("the build with the features did not come back: {e}"))?;
    Ok(report)
}

fn run(ctx: &Context) -> Result<DiffReport, String> {
    build(ctx, &[])?;
    let mut opts = contract::resolve(Overrides {
        config: Some(ctx.contract.clone()),
        fuzz: if ctx.recorded() { 0 } else { ctx.req.fuzz },
        // The inputs of the first run.
        seed: ctx.seed(),
        jobs: ctx.req.jobs,
        ..Overrides::default()
    })
    .map_err(|e| format!("{e:#}"))?;
    if let Some(pinned) = ctx.pinned_fuzz() {
        pinned.put(&mut opts);
    }
    diff::run(&opts).map_err(|e| format!("{e:#}"))
}

fn build(ctx: &Context, features: &[String]) -> Result<(), String> {
    let out = cargo(&ctx.dir, &build_args(ctx, "short", features), None);
    if let Some(e) = out.error {
        return Err(e);
    }
    if out.ok {
        return Ok(());
    }
    let first = problems(&out.text, "error").into_iter().next();
    Err(format!(
        "`cargo build` without the features fails: {}",
        first.unwrap_or_else(|| "see its output".to_string())
    ))
}

/// The programs and libraries that the featured build put in `target/` for the project itself.
fn outputs(ctx: &Context, features: &[String]) -> Result<Vec<PathBuf>, String> {
    let out = cargo(&ctx.dir, &build_args(ctx, "json", features), None);
    if !out.ok {
        return Err(out
            .error
            .unwrap_or_else(|| "`cargo build` with the features fails".to_string()));
    }
    Ok(uplifted(&out.text))
}

/// From `cargo build --message-format json`: what was copied out of `deps/`, which cargo does for
/// the packages of the workspace and for no dependency.
fn uplifted(messages: &str) -> Vec<PathBuf> {
    let kinds = ["bin", "cdylib", "dylib", "staticlib"];
    messages
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|m| m["reason"] == "compiler-artifact")
        .filter(|m| {
            let found = m["target"]["kind"].as_array();
            found.is_some_and(|k| k.iter().any(|k| kinds.iter().any(|w| k == w)))
        })
        .filter_map(|m| m["filenames"].as_array().cloned())
        .flatten()
        .filter_map(|f| f.as_str().map(PathBuf::from))
        .filter(|f| {
            f.parent()
                .and_then(Path::file_name)
                .is_some_and(|d| d != "deps")
                && f.is_file()
        })
        .collect()
}

fn verdict(ctx: &Context, featured: Check, r: &DiffReport) -> Check {
    if r.failed == 0 && r.known == 0 && r.partial.is_none() {
        if let Some(check) = written_not_compared(r, "default build: ") {
            return check.listed(not_compared(r, "default build: "));
        }
        let mut check = featured;
        check.reason = format!("{}; the default build matches too", check.reason);
        check.listed.extend(not_compared(r, "default build: "));
        check.listed.extend(notes(r, "default build: "));
        return check;
    }
    let first = r.groups.first().map_or_else(
        || "not every case was compared".to_string(),
        |g| g.failure.how.clone(),
    );
    let how = r.groups.iter().map(|g| {
        format!(
            "default build: {} ({} case(s); e.g. {})",
            g.failure.how, g.cases, g.example
        )
    });
    let facts = r
        .groups
        .iter()
        .map(|g| format!("default build failure {}", g.failure.id));
    Check::fail(
        "diff",
        format!(
            "the default build, which `cargo install` ships, differs in {} of {} cases: {first}",
            r.failed + r.known,
            r.total
        ),
    )
    .fix(format!(
        "{FIX}; replay with `cargo build` and then `{}`",
        ctx.replay_diff()
    ))
    .facts(facts)
    .details(how)
    .examples(examples(r))
    .listed(notes(r, "default build: "))
}
