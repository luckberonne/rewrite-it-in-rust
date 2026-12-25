//! `[diff.fuzz] generator = "cmd"`: inputs made by a program of the user.
//!
//! The program prints one input for the seed in `RIIR_SEED`. It knows the format of the input
//! better than any mutation does. One that fails, hangs or prints nothing stops the run, with the
//! seed to see why. One that repeats an input is asked for more seeds; with few inputs to give, the
//! run goes on with those it has and the report says how many that is.

use super::CaseSpec;
use super::DiffOptions;
use super::env;
use super::exec::{capture, exit, shell};
use super::files::Place;
use super::fresh;
use super::process::kill_tree;
use crate::fuzz::{MAX_SEED, Rng};
use anyhow::{Result, bail};
use std::collections::HashSet;
use std::process::Stdio;
use std::thread;
use std::time::{Duration, Instant};

/// Mixed into the seed, so that the generator's seeds don't depend on the mutations.
const SALT: u64 = 0x6E4E_12A7_09D3_5C41;

/// Problems listed before giving up: a broken generator breaks on every seed.
const ENOUGH: usize = 5;

/// What one run of the generator gave.
fn once(command: &str, seed: u64, opts: &DiffOptions) -> Result<Vec<u8>, String> {
    // `{root}` is the project here as in the other commands.
    let mut run = shell(&command.replace(fresh::ROOT, fresh::ROOT_VAR));
    let place = Place {
        root: Some(fresh::root(opts)),
        ..Place::default()
    };
    env::apply(&mut run, &CaseSpec::default(), opts, &place);
    run.env("RIIR_SEED", seed.to_string());
    if let Some(dir) = &opts.dir {
        run.current_dir(dir);
    }
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut run, 0);
    run.stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = run.spawn().map_err(|e| format!("cannot run it: {e}"))?;
    let out = capture(child.stdout.take());
    let err = capture(child.stderr.take());
    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if start.elapsed() > opts.timeout => {
                kill_tree(&mut child);
                let _ = child.wait();
                return Err(format!(
                    "it took more than {} s",
                    opts.timeout.as_secs_f64()
                ));
            }
            Ok(None) => thread::sleep(Duration::from_millis(2)),
            Err(e) => return Err(format!("cannot wait for it: {e}")),
        }
    };
    let wait = Duration::from_secs(1);
    let (stdout, cut) = out.recv_timeout(wait).unwrap_or_default();
    let (stderr, _) = err.recv_timeout(wait).unwrap_or_default();
    let (code, signal) = exit(status);
    if code != Some(0) {
        let how = match (code, signal) {
            (Some(c), _) => format!("exit {c}"),
            (None, Some(s)) => format!("signal {s}"),
            _ => "no exit status".to_string(),
        };
        let said = String::from_utf8_lossy(&stderr);
        let said = said.lines().next().unwrap_or("").trim();
        return Err(if said.is_empty() {
            how
        } else {
            format!("{how}: {said}")
        });
    }
    if cut || stdout.len() > MAX_SEED {
        return Err(format!("it printed more than {} KiB", MAX_SEED / 1024));
    }
    if stdout.is_empty() {
        return Err("it printed nothing".to_string());
    }
    Ok(stdout)
}

/// Repeats in a row after which the generator has no new input to give.
const EXHAUSTED: usize = 100;

/// Up to `n` distinct inputs from the generator, none in `seen` (which gets them). The seeds it is
/// asked with follow from `seed`, so the same run asks the same ones and gets the same inputs. A
/// seed that gives no input is an error, with what happened, and so is a generator with almost
/// nothing to give: less than a tenth of `n`, or one input for several.
pub(super) fn run(
    command: &str,
    n: usize,
    seed: u64,
    opts: &DiffOptions,
    seen: &mut HashSet<Vec<u8>>,
) -> Result<Vec<Vec<u8>>> {
    let mut rng = Rng::new(seed ^ SALT);
    let mut out = Vec::with_capacity(n);
    let mut problems = Vec::new();
    let (mut in_a_row, mut repeat) = (0, None);
    for _ in 0..2 * n + EXHAUSTED {
        if out.len() == n || problems.len() >= ENOUGH || in_a_row == EXHAUSTED {
            break;
        }
        let one = rng.next_u64() % 1_000_000_000;
        match once(command, one, opts) {
            Ok(data) if seen.insert(data.clone()) => {
                out.push(data);
                in_a_row = 0;
            }
            Ok(_) => {
                repeat = Some(one);
                in_a_row += 1;
            }
            Err(why) => problems.push(format!("RIIR_SEED={one}: {why}")),
        }
    }
    let least = n.div_ceil(10).max(2).min(n);
    if problems.is_empty() && out.len() >= least {
        return Ok(out);
    }
    if let Some(one) = repeat.filter(|_| out.len() < least) {
        problems.push(format!(
            "RIIR_SEED={one}: the same input as an earlier one or as a corpus file"
        ));
    }
    // The seed first: a report may show only the start of the line.
    bail!(
        "with --fuzz {} --seed {seed}, the generator `{command}` gave {} input(s) of the {n} asked for:\n  {}\nRun it by hand with the RIIR_SEED in the environment to see why, and make it print a non-empty input that differs from seed to seed",
        opts.fuzz,
        out.len(),
        problems.join("\n  ")
    )
}

/// How the inputs of a run were made, for the report.
#[derive(Debug, Clone, serde::Serialize)]
pub struct FuzzGenerator {
    /// Generated cases whose input is the generator's.
    pub inputs: usize,
    /// Generated cases whose input is a mutation of the corpus.
    pub mutated: usize,
    /// How many it was asked for, when it repeats itself and gave fewer.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub asked: Option<usize>,
}
