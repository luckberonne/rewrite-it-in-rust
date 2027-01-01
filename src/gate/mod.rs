//! `cargo riir gate`: one deterministic answer to "is this ported unit good?".
//!
//! A coding agent in a loop, or CI, runs it after every attempt. It compares the project with the
//! commit where the cases were pinned, not with the working tree alone, because an agent that wants
//! green can edit the rules. Every check runs, even when one fails, and each says pass, fail or
//! not checked. A check that could not look is no pass: the gate fails, unless the contract says
//! in `[[gate.skip]]` that the check does not apply.
//!
//! To add a check: write `fn(&Context) -> Check` in a module here and add it to [`CHECKS`], in the
//! order it should be listed. Give it `facts` that name the problem without numbers or paths that
//! change between attempts: they make the fingerprint.

mod assertions;
mod audit_check;
mod caveats;
pub mod container;
mod context;
mod crates;
mod default_build;
mod diff_check;
mod expected;
mod features;
mod fingerprint;
mod gaps_check;
mod imported;
mod in_use;
mod inputs;
mod loosened;
mod manifest;
mod original_tests;
mod project;
mod record;
mod render;
mod rules;
mod suppressed;
mod targets;
mod test_text;
#[cfg(test)]
mod tests;
mod tests_check;

pub use audit_check::{Preview as AuditPreview, preview as audit_preview};
pub use context::{Request, project_folder};
pub use record::Unit;
pub use render::text;

use crate::diff::FirstDiff;
use anyhow::Result;
use serde::Serialize;
use std::path::Path;
use std::process::ExitCode;

use context::Context;

/// What one check found.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub enum Status {
    #[serde(rename = "pass")]
    Pass,
    #[serde(rename = "fail")]
    Fail,
    /// The check could not look. It fails the gate.
    #[serde(rename = "not_checked")]
    NotChecked,
    /// The contract declares that the check does not apply.
    #[serde(rename = "n/a")]
    NotApplicable,
}

impl Status {
    /// Anything but a pass or a declared "does not apply" fails the gate.
    pub fn blocks(self) -> bool {
        matches!(self, Status::Fail | Status::NotChecked)
    }
}

/// The shortest case of one way in which `diff` fails: what it takes to see it without a second run.
#[derive(Debug, Clone, Default, Serialize)]
pub struct Example {
    /// A corpus file, a case of the contract or a generated input.
    pub case: String,
    /// Where a generated input that fails like this is kept.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub saved: Option<String>,
    /// The arguments of a generated case.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub args: Option<String>,
    /// The input after shrinking, escaped, when it is short.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub input: Option<String>,
    pub problems: Vec<String>,
    /// The first line that differs, when an output does.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub first_diff: Option<FirstDiff>,
}

#[derive(Debug, Clone, Serialize)]
pub struct Check {
    pub id: &'static str,
    pub status: Status,
    /// What is wrong, or what was looked at.
    pub reason: String,
    /// What to do about it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fix: Option<String>,
    /// A few examples, worst first.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub details: Vec<String>,
    /// On a failing `diff`: `examples[i]` is the shortest case of `details[i]`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub examples: Vec<Example>,
    /// Everything the check found that a person should read, with file and line. `details` has
    /// the first few; this has all of them, and the text report shows more of it than of `details`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub listed: Vec<String>,
    /// `false` on a pass that held nothing: there was no test to run or to keep. Absent otherwise.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub protected: Option<bool>,
    /// What names the problem, for the fingerprint.
    #[serde(skip)]
    pub facts: Vec<String>,
}

/// How many examples a check shows. The report is read at every attempt: it stays short.
const DETAILS: usize = 4;

impl Check {
    pub fn pass(id: &'static str, reason: impl Into<String>) -> Self {
        Self::new(id, Status::Pass, reason)
    }

    pub fn fail(id: &'static str, reason: impl Into<String>) -> Self {
        Self::new(id, Status::Fail, reason)
    }

    pub fn not_checked(id: &'static str, reason: impl Into<String>) -> Self {
        Self::new(id, Status::NotChecked, reason)
    }

    fn new(id: &'static str, status: Status, reason: impl Into<String>) -> Self {
        Check {
            id,
            status,
            reason: reason.into(),
            fix: None,
            details: Vec::new(),
            examples: Vec::new(),
            listed: Vec::new(),
            protected: None,
            facts: Vec::new(),
        }
    }

    pub fn fix(mut self, text: impl Into<String>) -> Self {
        self.fix = Some(text.into());
        self
    }

    /// Examples to show. Only the first few are kept.
    pub fn details(mut self, lines: impl IntoIterator<Item = String>) -> Self {
        self.details = lines.into_iter().take(DETAILS).collect();
        self
    }

    /// The case behind each of the `details`, in the same order.
    pub fn examples(mut self, cases: impl IntoIterator<Item = Example>) -> Self {
        self.examples = cases.into_iter().take(DETAILS).collect();
        self
    }

    /// A pass that had nothing to hold the port with.
    pub fn unprotected(mut self) -> Self {
        self.protected = Some(false);
        self
    }

    pub fn listed(mut self, lines: impl IntoIterator<Item = String>) -> Self {
        self.listed = lines.into_iter().collect();
        self
    }

    pub fn facts(mut self, facts: impl IntoIterator<Item = String>) -> Self {
        self.facts = facts.into_iter().collect();
        self
    }
}

/// A check, by the name the contract's `[[gate.skip]]` uses.
type Runner = fn(&Context) -> Check;

/// Every check, in the order they are listed. Everything here runs on every attempt. The ones that
/// the others rely on come first: a build that failed leaves the old binary for `diff` to run.
const CHECKS: &[(&str, Runner)] = &[
    ("sources", rules::sources),
    ("guard", rules::guard),
    ("build", project::build),
    ("diff", diff_check::diff),
    ("compared", diff_check::compared),
    ("audit", audit_check::audit),
    ("gaps", gaps_check::gaps),
    ("clippy", project::clippy),
    ("tests", tests_check::tests),
    ("assertions", assertions::assertions),
    ("original_tests", original_tests::original_tests),
];

/// The answer, for people and for `--json`.
#[derive(Debug, Serialize)]
pub struct Report {
    pub passed: bool,
    /// 0 pass, 1 fail.
    pub exit: u8,
    /// The commit the cases were pinned at.
    pub base: String,
    pub checks: Vec<Check>,
    /// The same text for the same problems, between attempts: if it did not change, the agent is stuck.
    pub fingerprint: String,
    /// What to open first.
    pub look_first: Vec<String>,
    /// The seed of `--fuzz`: with it the same inputs come back.
    pub seed: Option<u64>,
    pub replay: String,
    /// What the pass does not cover, said next to it: the environment that changes what was judged.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub caveats: Vec<String>,
    /// The image of the container without network where it ran.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub container: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub recorded: Option<String>,
    /// With `--unit`: the program was not seen to reach the port, or nothing could tell.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub not_in_use: Option<String>,
    /// With `--unit`: where the unit stands after this run, and what to do next.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub unit: Option<crate::next::Note>,
}

/// Run every check. An error means the gate could not judge at all (exit 2): no such base, no
/// contract, not a repository.
pub fn judge(req: &Request) -> Result<Report> {
    judge_for(req, None)
}

/// `judge`, for a unit when `unit`: the run that passes it must not be one a port can be fitted to.
fn judge_for(req: &Request, unit: Option<&str>) -> Result<Report> {
    if let Some(image) = crate::contract::container(&req.dir)
        && !container::inside()?
    {
        anyhow::bail!(
            "`container` in [gate] of riir.toml says that the gate runs in {image}, and this is not it"
        );
    }
    let ctx = Context::open(req)?;
    let mut checks: Vec<Check> = CHECKS
        .iter()
        .map(|(id, run)| decide(&ctx, id, *run))
        .collect();
    let mut not_in_use = None;
    if let Some(id) = unit {
        let at = checks
            .iter()
            .position(|c| c.id == "compared")
            .map_or(checks.len(), |i| i + 1);
        checks.insert(at, inputs::fresh(&ctx));
        not_in_use = in_use::check(&ctx, id, &mut checks);
    }
    written_by_the_run(&ctx, &mut checks);
    let passed = checks.iter().all(|c| !c.status.blocks());
    let seed = ctx.seed();
    Ok(Report {
        passed,
        exit: u8::from(!passed),
        base: ctx.base_name(),
        fingerprint: fingerprint::of(&checks),
        look_first: look_first(&checks),
        replay: ctx.replay(seed),
        caveats: caveats::of(&ctx),
        container: container::image(),
        seed,
        checks,
        recorded: None,
        not_in_use,
        unit: None,
    })
}

/// What is weaker in the project than at `commit`, by the checks that the gate judges against its
/// base: one line each. For a new pin, which would become that base.
pub(crate) fn against(dir: &Path, commit: &str) -> Result<Vec<String>> {
    let ctx = Context::held(dir, commit)?;
    let cargo = |found: bool| found || ctx.dir.join("Cargo.toml").is_file();
    let tests = cargo(ctx.base.has(Path::new("Cargo.toml"))?);
    let mut found = Vec::new();
    for (id, run) in CHECKS {
        let asked =
            matches!(*id, "sources" | "guard") || matches!(*id, "tests" | "assertions") && tests;
        if !asked {
            continue;
        }
        let run = if *id == "tests" {
            tests_check::held
        } else {
            *run
        };
        let check = decide(&ctx, id, run);
        if !check.status.blocks() {
            continue;
        }
        if check.details.is_empty() {
            found.push(format!("{id}: {}", check.reason));
        }
        found.extend(check.details.iter().map(|line| format!("{id}: {line}")));
    }
    // The lints switched off are judged with clippy, which a pin has no need to run.
    if tests && ctx.skipped("clippy").is_none() {
        found.extend(project::suppressed(&ctx).map(|c| format!("{}: {}", c.id, c.reason)));
    }
    Ok(found)
}

/// The guard ran before the tests and the commands of the cases, and what they write into a fixture
/// would only fail the next run. It is asked again after them, so that this run says it.
fn written_by_the_run(ctx: &Context, checks: &mut [Check]) {
    let Some(guard) = checks
        .iter_mut()
        .find(|c| c.id == "guard" && c.status == Status::Pass)
    else {
        return;
    };
    let mut again = decide(ctx, "guard", rules::guard);
    if again.status == Status::Pass {
        return;
    }
    again.reason = format!(
        "written during this run, by a test or a command that it ran: {}",
        again.reason
    );
    again.fix = again.fix.map(|fix| {
        format!(
            "have it write under `target/`, or a path that the `.gitignore` of the base leaves out (a new line counts once it is in the pinned commit); {fix}"
        )
    });
    *guard = again;
}

/// Run the check, unless the contract says it does not apply.
fn decide(ctx: &Context, id: &'static str, run: Runner) -> Check {
    match ctx.skipped(id) {
        Some(reason) => {
            let mut c = Check::pass(id, format!("declared not applicable: {reason}"));
            c.status = Status::NotApplicable;
            c
        }
        None => run(ctx),
    }
}

/// The first things to open: the checks that fail, with what to do. A change to the rules comes
/// first, then the build, so that what the agent reads first is what blocks the rest.
fn look_first(checks: &[Check]) -> Vec<String> {
    checks
        .iter()
        .filter(|c| c.status.blocks())
        .take(3)
        .map(|c| {
            let hint = c.fix.as_deref().or(c.details.first().map(String::as_str));
            match hint {
                Some(h) => format!("{}: {h}", c.id),
                None => format!("{}: {}", c.id, c.reason),
            }
        })
        .collect()
}

/// `cargo riir gate`.
pub fn run(req: &Request, json: bool, unit: Option<&str>) -> Result<ExitCode> {
    record::validate(req)?;
    let mut report = judge_for(req, unit)?;
    if let Some(id) = unit {
        report.caveats.extend(crate::next::pin_caveat(&req.dir, id));
        report.unit = Some(crate::next::finish_gate(
            &req.dir,
            id,
            report.passed,
            &report.fingerprint,
            report.not_in_use.is_none(),
        )?);
    }
    if report.passed {
        report.recorded = record::register(req)?;
    } else if req.record.is_some() {
        report.recorded = Some("not recorded: the gate did not pass".to_string());
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print!("{}", text(&report));
    }
    Ok(ExitCode::from(report.exit))
}
