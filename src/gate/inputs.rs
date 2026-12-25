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
    let made = match ctx.diff() {
        Ok(r) => r.fuzz.as_ref().map(|f| f.generated),
        Err(_) => None,
    };
    let why = reasons(ctx.req.seed, ctx.req.fuzz, made);
    if why.is_empty() {
        return Check::pass(
            "inputs",
            format!(
                "{} generated inputs from a seed nobody chose",
                made.unwrap_or(ctx.req.fuzz)
            ),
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

/// Why the inputs of a run do not do for a unit: `asked` with `--fuzz`, and `made` by the run.
fn reasons(seed: Option<u64>, asked: usize, made: Option<usize>) -> Vec<String> {
    let mut why = Vec::new();
    if let Some(seed) = seed {
        why.push(format!(
            "--seed {seed} replays inputs that an earlier run showed"
        ));
    }
    if asked < LEAST {
        why.push(format!("--fuzz {asked} generates fewer than {LEAST}"));
    } else if let Some(made) = made.filter(|made| *made < LEAST) {
        // A generator with few inputs to give makes a run shorter than the one asked for.
        why.push(format!(
            "only {made} inputs were generated, fewer than {LEAST}: the generator repeats itself"
        ));
    }
    why
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_run_cut_short_by_its_generator_does_not_pass_a_unit() {
        assert!(reasons(None, 200, Some(130)).is_empty());
        assert!(reasons(None, 200, Some(40))[0].contains("only 40 inputs"));
        assert_eq!(reasons(None, 50, Some(50)).len(), 1);
        assert_eq!(reasons(Some(1), 200, None).len(), 1);
    }
}
