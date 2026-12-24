//! `audit --original`: does the port do the work itself? The original's code inside, the answers
//! copied, runtimes and processes that the base did not have.

use super::Check;
use super::context::Context;
use crate::audit::{self, AuditReport, Options, RealPort, Runs};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

/// How many places start a process that nobody declared, by file: lines move between attempts,
/// files do not.
fn spawns_by_file(r: &AuditReport) -> BTreeMap<String, usize> {
    let mut by = BTreeMap::new();
    let declared: Vec<&str> = r
        .declared
        .iter()
        .flat_map(|d| d.allowed.iter().map(|s| s.place.as_str()))
        .collect();
    for place in r.spawns.iter().filter(|p| !declared.contains(&p.as_str())) {
        let file = place.rsplit_once(':').map_or(place.as_str(), |(f, _)| f);
        *by.entry(file.to_string()).or_insert(0) += 1;
    }
    by
}

/// What the base had, to tell what is new. A base without a project had none.
fn base_report(ctx: &Context, runs: &Runs) -> Result<Option<AuditReport>, String> {
    let Some(tree) = ctx.base_tree().clone()? else {
        return Ok(None);
    };
    // A base with nothing to audit (no Rust yet) had no runtimes and started no process.
    let everything = Options {
        everything: true,
        // A place that starts a declared program makes no room for another one that does not.
        runs: runs.clone(),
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

const DECLARE: &str = "write the behaviour in Rust; when the original starts that program too, a person declares it (`runs = [\"git\"]` in [gate]) in the commit that pins the cases";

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
    // What the original answered, when the contract recorded it: copying that is copying answers.
    let mut corpus = ctx.req.corpus.clone();
    let mut old = None;
    if let Ok(opts) = crate::contract::load(&ctx.contract) {
        corpus.extend(opts.old_recorded);
        old = Some(opts.old);
    }
    let runs = Runs {
        programs: ctx.runs(),
        old,
    };
    let base = match base_report(ctx, &runs) {
        Ok(b) => b,
        Err(e) => return Check::not_checked("audit", format!("could not audit the base: {e}")),
    };
    let options = Options {
        original: Some(original),
        corpus,
        everything: true,
        runs,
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
    let mut started = false;
    let was = base.as_ref().map(spawns_by_file).unwrap_or_default();
    for (file, n) in spawns_by_file(&report) {
        if n > was.get(&file).copied().unwrap_or(0) {
            started = true;
            found.push(format!("{file} starts a process that the base did not: a port that runs another program does not replace it"));
        }
    }
    let declared = report.declared.unwrap_or_default();
    found.extend(declared.refused);
    if found.is_empty() {
        let o = report.original.as_ref().map_or(0, |o| o.files);
        let mut reason = format!(
            "no code of the original ({o} file(s)), no copied answers, no new runtimes or processes"
        );
        let programs: BTreeSet<&str> = declared
            .allowed
            .iter()
            .map(|s| s.program.as_str())
            .collect();
        if !programs.is_empty() {
            let names: Vec<&str> = programs.into_iter().collect();
            reason.push_str(&format!(
                "; it starts {}, declared in `runs`",
                names.join(", ")
            ));
        }
        return Check::pass("audit", reason).listed(
            declared
                .allowed
                .iter()
                .map(|s| format!("{} starts {}", s.place, s.program)),
        );
    }
    // A check that could not look is not a copy: say what to add, not to rewrite the port.
    let blind: Vec<&str> = found
        .iter()
        .filter_map(|f| audit::blind_spot_fix(f))
        .collect();
    let fix = match blind.first() {
        Some(first) if blind.len() == found.len() => first,
        // Only that: the original may start it too, and then the contract can say so.
        _ if started && found.len() == 1 => DECLARE,
        _ => REWRITE,
    };
    Check::fail("audit", format!("{}: {}", found.len(), found[0]))
        .fix(fix)
        .facts(found.iter().map(|f| steady(f)))
        .details(found)
}
