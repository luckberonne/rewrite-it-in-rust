//! Running only the original, on the cases of the contract, to look at what it does.

use super::exec::{broken, quoted_placeholder};
use super::files::Files;
use super::input::Original;
use super::time::Limits;
use super::{CaseSpec, DiffOptions, cases, reaper};
use crate::diff::exec::at;
use anyhow::{Result, bail};

/// What ran.
#[derive(Debug, Default)]
pub(crate) struct Ran {
    pub(crate) cases: usize,
    pub(crate) generated: usize,
    pub(crate) seed: Option<u64>,
    /// The cases that did not run to the end, and why.
    pub(crate) broken: Vec<(String, String)>,
}

/// Runs `old` once on every case, and on the inputs of `fuzz`, one after the other. `after` is
/// called when each ends. Nothing is compared.
pub(crate) fn run_original(opts: &DiffOptions, after: &mut dyn FnMut(&CaseSpec)) -> Result<Ran> {
    if opts.old.is_empty() {
        bail!("the contract has no `old`, so there is no original to run");
    }
    if let Some(it) = quoted_placeholder(&opts.old) {
        bail!("don't put quotes around {it}: the path is already passed safely quoted");
    }
    let _interrupted = reaper::Session::start();
    let mut specs = cases::build_cases(opts)?;
    let mut ran = Ran {
        cases: specs.len(),
        ..Ran::default()
    };
    let fuzzed = match opts.fuzz {
        0 => None,
        _ => Some(cases::fuzz_cases(opts, &specs)?),
    };
    if let Some(f) = &fuzzed {
        ran.generated = f.cases.len();
        ran.seed = Some(f.seed);
        specs.extend(f.cases.iter().map(|c| c.0.clone()));
    }
    let files = Files::new(opts, &specs)?;
    for (index, case) in specs.iter().enumerate() {
        let input = case.input.as_ref();
        let original = input.and_then(|i| Original::read(i, at(opts.dir.as_deref(), i)).ok());
        let limit = Limits::new(case, opts).original();
        let out = files.run("old", &opts.old, case, index, limit, original.as_ref());
        if let Some(why) = broken("the original", &out) {
            ran.broken.push((case.name.clone(), why));
        }
        after(case);
    }
    Ok(ran)
}
