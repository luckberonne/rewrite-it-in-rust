//! Pinning what has a pin already. `gate --unit` and `guard` judge against the newest pin, so a
//! second one is held to the first by the rules of `guard`: whoever could loosen the contract,
//! commit and pin again would choose the rules that judge the port. Only a person takes a pin
//! back (`unit reopen`).
//!
//! A unit of another name that has files of this one is this one: its pin counts too.

use super::state::{State, Status};
use crate::contract;
use crate::guard::{self, Base, Own, Snapshot};
use anyhow::{Context, Result, bail};
use std::path::Path;
use std::process::Command;

/// The pins that a new pin of `lead`, with the files `sources`, may not be weaker than, and the
/// unit of each. None for a unit that a person reopened: that is what it was reopened for.
fn pins<'a>(st: &'a State, lead: &'a str, sources: &[String]) -> Vec<(&'a str, &'a str)> {
    if st.is_reopened(lead) {
        return Vec::new();
    }
    st.unit
        .iter()
        .filter(|(id, e)| match e.status {
            // One that is being ported, or parked, is refused by the state itself.
            Status::Pinned => id.as_str() == lead,
            Status::Passed => id.as_str() != lead && e.has_any(sources),
            _ => false,
        })
        .filter_map(|(id, e)| Some((id.as_str(), e.pin.as_deref()?)))
        .collect()
}

/// What is compared is what is on disk, so that has to be what is pinned.
fn at_head(dir: &Path, commit: &str) -> Result<bool> {
    let head = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["rev-parse", "HEAD"])
        .output()
        .context("cannot run `git`")?;
    if String::from_utf8_lossy(&head.stdout).trim() != commit {
        return Ok(false);
    }
    super::pin_files::check(dir)?;
    // Git can be told not to look at a file, so the contract is read from both.
    let held = Snapshot::exact(dir, commit)?.read(Path::new(contract::FILE))?;
    let here = std::fs::read(dir.join(contract::FILE)).ok();
    Ok(matches!((held, here), (Some(a), Some(b)) if guard::same_content(&a, &b)))
}

/// What is weaker now than at `pin`, or changed so that only a person can tell, one line each.
fn weaker_than(dir: &Path, pin: &str) -> Result<Vec<String>> {
    let path = dir.join(contract::FILE);
    // The pin itself, not where the branch left it: a history that was rewritten is no way round.
    let base = Base::Commit(pin.to_string());
    let verdict = guard::check_except(&path, &base, Own::default())?;
    let mut found: Vec<String> = verdict
        .findings
        .iter()
        .map(|f| format!("{}: {}", f.key, f.what))
        .collect();
    let original = std::fs::read_to_string(&path)
        .ok()
        .and_then(|t| contract::raw(&t).ok())
        .and_then(|f| f.gate.original);
    if let Some(original) = original {
        let then = Snapshot::exact(dir, pin)?;
        let what = guard::changed(&then, dir, &original, &|_| false)?;
        found.extend(what.map(|w| format!("the original: {w}")));
    }
    Ok(found)
}

/// Refuse a pin that is weaker than the one there is. `Some` with the pin that `lead` had when
/// there was one and it holds.
pub fn check(
    dir: &Path,
    st: &State,
    lead: &str,
    sources: &[String],
    commit: &str,
) -> Result<Option<String>> {
    let pins = pins(st, lead, sources);
    if pins.is_empty() {
        return Ok(None);
    }
    if !at_head(dir, commit)? {
        bail!(
            "{lead} is held to a pin that there is already: commit the rules and pin at HEAD, so that what is compared is what gets pinned"
        );
    }
    let mut had = None;
    for (unit, pin) in pins {
        let short: String = pin.chars().take(10).collect();
        let whose = if unit == lead {
            format!("{lead} is pinned at {short}")
        } else {
            format!("{lead} has files of {unit}, which passed with the pin {short}")
        };
        let reopen = format!(
            "a person takes that pin back: `cargo riir unit reopen {unit} --reason \"…\"` (the agent hooks refuse it to an agent)"
        );
        let found = weaker_than(dir, pin)
            .with_context(|| format!("{whose}, and the rules cannot be compared with it. If that commit is gone, {reopen}"))?;
        if !found.is_empty() {
            let shown: Vec<&str> = found.iter().take(12).map(String::as_str).collect();
            let more = match found.len() - shown.len() {
                0 => String::new(),
                n => format!("\n  and {n} more (`cargo riir guard --base {short}`)"),
            };
            bail!(
                "{whose}, and the contract is weaker now, or changed so that only a person can tell:\n  {}{more}\nThe pin stays. Put these back as they were at {short} and commit; cases may be added. If the change is right, {reopen}",
                shown.join("\n  ")
            );
        }
        had = had.or((unit == lead).then_some(short));
    }
    Ok(had)
}
