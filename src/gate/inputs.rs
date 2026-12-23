//! The run that passes a unit draws its generated inputs: with a seed given or only a few of them,
//! they are known before the port is written, and a port can be fitted to exactly those.

use super::Check;
use super::context::Context;

/// Fewer generated inputs than this are a smoke test, not a verdict.
pub(super) const LEAST: usize = 100;

pub(super) fn fresh(ctx: &Context) -> Check {
    if ctx.recorded() {
        return Check::pass(
            "inputs",
            "the contract compares with a recording: nothing is generated",
        );
    }
    let mut why = Vec::new();
    if let Some(seed) = ctx.req.seed {
        why.push(format!(
            "--seed {seed} replays inputs that an earlier run showed"
        ));
    }
    if ctx.req.fuzz < LEAST {
        why.push(format!(
            "--fuzz {} generates fewer than {LEAST}",
            ctx.req.fuzz
        ));
    }
    if why.is_empty() {
        return Check::pass(
            "inputs",
            format!("{} generated inputs from a seed nobody chose", ctx.req.fuzz),
        );
    }
    Check::fail(
        "inputs",
        format!(
            "a run that passes a unit draws its inputs: {}",
            why.join(", ")
        ),
    )
    .fix("run `cargo riir gate --unit <id>` again with no --seed and --fuzz at least 100 (the default is 200); to replay a failure use `--base <pin>` with that seed")
    .facts(["replayed or short run for a unit".to_string()])
    .details(why)
}
