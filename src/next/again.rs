//! Pinning what has a pin already. `gate --unit` and `guard` judge against the newest pin, so a
//! second one is held to the first by what the gate judges against its base: whoever could loosen it,
//! commit and pin again would choose the rules that judge the port. Only a person takes a pin
//! back (`unit reopen`).
//!
//! A unit of another name that has files of this one is this one: its pin counts too.

use super::state::{State, Status};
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
        // A unit that has files of this one is this one under another name, whatever it is now.
        // What `lead` is when it is not `pinned` is refused by the state itself.
        .filter(|(id, e)| {
            if id.as_str() == lead {
                e.status == Status::Pinned
            } else {
                e.has_any(sources)
            }
        })
        .filter_map(|(id, e)| Some((id.as_str(), e.pin.as_deref()?)))
        .collect()
}

/// What is judged is what is on disk, so that has to be what is pinned.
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
    super::pin_files::as_committed(dir, commit)?;
    Ok(true)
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
            let status = st.status(unit);
            format!("{lead} has files of {unit}, which is {status}, with the pin {short}")
        };
        let reopen = format!(
            "a person takes that pin back: `cargo riir unit reopen {unit} --reason \"…\"` (the agent hooks refuse it to an agent)"
        );
        let found = crate::gate::against(dir, pin)
            .with_context(|| format!("{whose}, and the rules cannot be compared with it. If that commit is gone, {reopen}"))?;
        if !found.is_empty() {
            let shown: Vec<&str> = found.iter().take(12).map(String::as_str).collect();
            let more = match found.len() - shown.len() {
                0 => String::new(),
                n => format!("\n  and {n} more (`cargo riir gate --base {short}` lists them)"),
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
