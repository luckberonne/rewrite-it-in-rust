//! `audit --original`: does the port do the work itself? The original's code inside, the answers
//! copied, runtimes and processes that the base did not have.

use super::Check;
use super::context::Context;
use crate::audit::{self, AuditReport, Options, RealPort};
use std::collections::BTreeMap;
use std::path::PathBuf;

/// How many places start a process, by file: lines move between attempts, files do not.
fn spawns_by_file(r: &AuditReport) -> BTreeMap<String, usize> {
    let mut by = BTreeMap::new();
    for place in &r.spawns {
        let file = place.rsplit_once(':').map_or(place.as_str(), |(f, _)| f);
        *by.entry(file.to_string()).or_insert(0) += 1;
    }
    by
}

/// What the base had, to tell what is new. A base without a project had none.
fn base_report(ctx: &Context) -> Result<Option<AuditReport>, String> {
    let Some(tree) = ctx.base_tree().clone()? else {
        return Ok(None);
    };
    // A base with nothing to audit (no Rust yet) had no runtimes and started no process.
    let everything = Options {
        everything: true,
        ..Options::default()
    };
    Ok(audit::audit_with(&tree, &everything).ok())
}

/// The numbers in a message change with every attempt; what it says does not.
fn steady(text: &str) -> String {
    text.chars()
        .map(|c| if c.is_ascii_digit() { '#' } else { c })
        .collect()
}

const REWRITE: &str = "write the behaviour in Rust: no text of the original, no stored answers, no other program to run";

pub(super) fn audit(ctx: &Context) -> Check {
    let Some(original) = ctx
        .req
        .original
        .clone()
        .or_else(|| ctx.keys.original.clone())
    else {
        return Check::not_checked("audit", "the original program was not given").fix(
            "pass `--original <dir of the original>`, or set `original` in [gate] of riir.toml",
        );
    };
    let original: PathBuf = ctx.dir.join(original);
    let base = match base_report(ctx) {
        Ok(b) => b,
        Err(e) => return Check::not_checked("audit", format!("could not audit the base: {e}")),
    };
    // What the original answered, when the contract recorded it: copying that is copying answers.
    let mut corpus = ctx.req.corpus.clone();
    if let Ok(opts) = crate::contract::load(&ctx.contract) {
        corpus.extend(opts.old_recorded);
    }
    let options = Options {
        original: Some(original),
        corpus,
        everything: true,
    };
    let report = match audit::audit_with(&ctx.dir, &options) {
        Ok(r) => r,
        Err(e) => return Check::not_checked("audit", format!("{e:#}")),
    };
    let runtimes_before = base.as_ref().map_or(0, |b| b.runtimes.len());
    let gates = RealPort {
        original: options.original.clone(),
        corpus: options.corpus.clone(),
        max_original: Some(0),
        max_answers: Some(0),
        max_runtimes: Some(runtimes_before),
        max_gaps: None,
    };
    let mut found = gates.failures(&report);
    let was = base.as_ref().map(spawns_by_file).unwrap_or_default();
    for (file, n) in spawns_by_file(&report) {
        if n > was.get(&file).copied().unwrap_or(0) {
            found.push(format!("{file} starts a process that the base did not: a port that runs another program does not replace it"));
        }
    }
    if found.is_empty() {
        let o = report.original.as_ref().map_or(0, |o| o.files);
        return Check::pass(
            "audit",
            format!(
                "no code of the original ({o} file(s)), no copied answers, no new runtimes or processes"
            ),
        );
    }
    // A check that could not look is not a copy: say what to add, not to rewrite the port.
    let blind: Vec<&str> = found
        .iter()
        .filter_map(|f| audit::blind_spot_fix(f))
        .collect();
    let fix = match blind.first() {
        Some(first) if blind.len() == found.len() => first,
        _ => REWRITE,
    };
    Check::fail("audit", format!("{}: {}", found.len(), found[0]))
        .fix(fix)
        .facts(found.iter().map(|f| steady(f)))
        .details(found)
}
