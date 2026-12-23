//! `riir.migrate.toml`: where each unit of a migration stands.
//!
//! Only this tool writes it (`cargo riir unit …`, `cargo riir gate --unit`), so that an agent cannot
//! mark work as done, and a new context can read where the last one stopped. Like `riir.ported.toml`
//! it sits next to `riir.toml` and is committed: it is a fact about the project that a colleague, CI
//! and the agent after a crash all need, not a measure of one machine (that is `.riir/`). Units are
//! sorted by id, one table each, so two branches that move different units merge without a conflict.
//! A unit with no entry is pending.

use super::lock::{Lock, write_atomic};
use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

pub const FILE: &str = "riir.migrate.toml";

const HEADER: &str = "# Written by `cargo riir unit` and `cargo riir gate --unit`: do not edit it by hand. Commit it.\n\
                      # `cargo riir next --resume` says where the work stands.\n";

/// Attempts after which the unit is too big for one go, whatever the failures were.
const SPLIT_AFTER: u32 = 5;
const PARK_AFTER: u32 = 6;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Pending,
    /// Its cases are committed: from here the contract is frozen.
    Pinned,
    Porting,
    Passed,
    Parked,
}

impl std::fmt::Display for Status {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Status::Pending => "pending",
            Status::Pinned => "pinned",
            Status::Porting => "porting",
            Status::Passed => "passed",
            Status::Parked => "parked",
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub status: Status,
    /// The commit of the cases: what `gate` compares with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<String>,
    /// Gate runs that judged the unit.
    #[serde(default)]
    pub attempts: u32,
    /// Of the last failing run.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    /// How many runs in a row failed with that fingerprint.
    #[serde(default)]
    pub repeats: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reason: Option<String>,
    /// The modules of a cycle that is ported whole: the id is the first of them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub members: Vec<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    #[serde(default)]
    pub unit: BTreeMap<String, Entry>,
}

/// What to tell the agent after a gate run.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Note {
    pub unit: String,
    pub status: Status,
    pub attempts: u32,
    pub repeats: u32,
    pub advice: String,
}

pub fn load(dir: &Path) -> Result<State> {
    let path = dir.join(FILE);
    match std::fs::read_to_string(&path) {
        Ok(text) => toml::from_str(&text).with_context(|| {
            format!(
                "{}: not a migration state (written by the tool: restore it from git)",
                path.display()
            )
        }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(State::default()),
        Err(e) => Err(e).with_context(|| format!("cannot read {}", path.display())),
    }
}

/// Read, change and write under the lock. A refused change writes nothing.
pub fn update<T>(dir: &Path, change: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
    let path = dir.join(FILE);
    let _lock = Lock::take(&path)?;
    let mut state = load(dir)?;
    let out = change(&mut state)?;
    let body = toml::to_string(&state)?;
    write_atomic(&path, &format!("{HEADER}\n{body}"))?;
    Ok(out)
}

impl State {
    pub fn status(&self, id: &str) -> Status {
        self.unit.get(id).map_or(Status::Pending, |e| e.status)
    }

    /// The units whose cases are committed and whose port has not passed: the rules are frozen for them.
    pub fn in_flight(&self) -> Vec<String> {
        self.unit
            .iter()
            .filter(|(_, e)| matches!(e.status, Status::Pinned | Status::Porting))
            .map(|(id, _)| id.clone())
            .collect()
    }

    /// Every id that counts as ported through this file, with the members of a cycle.
    pub fn passed(&self) -> impl Iterator<Item = &str> {
        self.unit
            .iter()
            .filter(|(_, e)| e.status == Status::Passed)
            .flat_map(|(id, e)| {
                std::iter::once(id.as_str()).chain(e.members.iter().map(String::as_str))
            })
    }

    /// Parked ids (a cycle's members too) and why.
    pub fn parked(&self) -> BTreeMap<&str, &str> {
        let mut out = BTreeMap::new();
        for (id, e) in self.unit.iter().filter(|(_, e)| e.status == Status::Parked) {
            let why = e.reason.as_deref().unwrap_or("");
            out.insert(id.as_str(), why);
            for m in &e.members {
                out.insert(m.as_str(), why);
            }
        }
        out
    }

    /// Fix the cases of the unit at `commit`. Only before the port starts.
    pub fn pin(&mut self, id: &str, commit: &str, members: &[String]) -> Result<()> {
        match self.unit.get(id).map(|e| e.status) {
            None | Some(Status::Pending | Status::Pinned) => {}
            Some(Status::Porting) => bail!(
                "{id} is being ported: its cases stay as they were pinned, or the port could pick its own. \
                 To start over, `cargo riir unit forget {id}` (the person decides that)"
            ),
            Some(Status::Passed) => bail!("{id} already passed the gate: nothing to pin"),
            Some(Status::Parked) => bail!("{id} is parked: `cargo riir unit unpark {id}` first"),
        }
        self.unit.insert(
            id.to_string(),
            Entry {
                status: Status::Pinned,
                pin: Some(commit.to_string()),
                attempts: 0,
                fingerprint: None,
                repeats: 0,
                reason: None,
                members: members.iter().filter(|m| *m != id).cloned().collect(),
            },
        );
        Ok(())
    }

    /// The commit the gate must compare with, if the unit may be gated now.
    pub fn gateable(&self, id: &str) -> Result<&str> {
        let Some(e) = self.unit.get(id) else {
            bail!(
                "{id} has no pinned cases: `cargo riir unit pin {id}` first (the cases come before the port)"
            );
        };
        match (e.status, e.pin.as_deref()) {
            (Status::Pinned | Status::Porting, Some(pin)) => Ok(pin),
            (Status::Passed, _) => {
                bail!("{id} already passed the gate: take the next unit with `cargo riir next`")
            }
            (Status::Parked, _) => bail!(
                "{id} is parked ({}): `cargo riir unit unpark {id}` to go on",
                e.reason.as_deref().unwrap_or("no reason")
            ),
            _ => bail!("{id} has no pinned cases: `cargo riir unit pin {id}` first"),
        }
    }

    /// Record a gate run that judged the unit. Only a passing run makes it `passed`.
    pub fn record(&mut self, id: &str, passed: bool, fingerprint: &str) -> Result<Note> {
        self.gateable(id)?;
        let Some(e) = self.unit.get_mut(id) else {
            bail!("{id} is not in {FILE}");
        };
        e.attempts += 1;
        if passed {
            e.status = Status::Passed;
            e.fingerprint = None;
            e.repeats = 0;
        } else {
            e.status = Status::Porting;
            e.repeats = if e.fingerprint.as_deref() == Some(fingerprint) {
                e.repeats + 1
            } else {
                1
            };
            e.fingerprint = Some(fingerprint.to_string());
        }
        let advice = if passed {
            format!("{id} passed. Take the next one: `cargo riir next`.")
        } else {
            advice(id, e.attempts, e.repeats)
        };
        Ok(Note {
            unit: id.to_string(),
            status: e.status,
            attempts: e.attempts,
            repeats: e.repeats,
            advice,
        })
    }

    pub fn park(&mut self, id: &str, reason: &str) -> Result<()> {
        if reason.trim().is_empty() {
            bail!(
                "say why: `cargo riir unit park {id} --reason \"…\"` (the next context needs it)"
            );
        }
        match self.unit.get_mut(id) {
            Some(e) if e.status == Status::Passed => {
                bail!("{id} passed the gate: it is done, not parked")
            }
            Some(e) if e.status == Status::Parked => bail!("{id} is already parked"),
            Some(e) => {
                e.status = Status::Parked;
                e.reason = Some(reason.trim().to_string());
            }
            None => {
                self.unit.insert(
                    id.to_string(),
                    Entry {
                        status: Status::Parked,
                        pin: None,
                        attempts: 0,
                        fingerprint: None,
                        repeats: 0,
                        reason: Some(reason.trim().to_string()),
                        members: Vec::new(),
                    },
                );
            }
        }
        Ok(())
    }

    /// Back to where it was: `porting` if it had attempts, `pinned` if it had cases, else pending.
    pub fn unpark(&mut self, id: &str) -> Result<Status> {
        let Some(e) = self.unit.get_mut(id).filter(|e| e.status == Status::Parked) else {
            bail!("{id} is not parked");
        };
        e.reason = None;
        e.repeats = 0;
        e.fingerprint = None;
        let back = match (e.pin.is_some(), e.attempts) {
            (false, _) => Status::Pending,
            (true, 0) => Status::Pinned,
            (true, _) => Status::Porting,
        };
        if back == Status::Pending {
            self.unit.remove(id);
        } else {
            e.status = back;
        }
        Ok(back)
    }

    /// Drop the entry (a unit that was split has new ids). Never one that passed.
    pub fn forget(&mut self, id: &str) -> Result<()> {
        match self.unit.get(id).map(|e| e.status) {
            None => bail!("{id} has no entry in {FILE}"),
            Some(Status::Passed) => bail!(
                "{id} passed the gate. To undo a port, `cargo riir ported remove` its Rust path, and say why in the commit"
            ),
            Some(_) => {
                self.unit.remove(id);
                Ok(())
            }
        }
    }
}

/// What to do after a failure: the ladder from "fix it" to "give it up for now".
fn advice(id: &str, attempts: u32, repeats: u32) -> String {
    let level = if repeats >= 4 || attempts >= PARK_AFTER {
        4
    } else if repeats == 3 || attempts >= SPLIT_AFTER {
        3
    } else {
        repeats.min(2)
    };
    match level {
        1 => "Fix what the report says, then run the gate again.".into(),
        2 => "The same failure twice: the last change did not touch it. Start with a fresh context: `cargo riir next --resume` says where the work stands.".into(),
        3 => format!("Still stuck. Split the unit in smaller ones, port the smallest first, and `cargo riir unit forget {id}`."),
        _ => format!("Park it and go on: `cargo riir unit park {id} --reason \"…\"`, then `cargo riir next`."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pinned(id: &str) -> State {
        let mut s = State::default();
        s.pin(id, "abc", &[]).unwrap();
        s
    }

    #[test]
    fn a_unit_without_cases_cannot_be_gated() {
        let s = State::default();
        assert!(s.gateable("a").unwrap_err().to_string().contains("pin"));
    }

    #[test]
    fn only_a_passing_run_passes_and_a_passed_unit_stays() {
        let mut s = pinned("a");
        assert_eq!(s.record("a", false, "f1").unwrap().status, Status::Porting);
        let n = s.record("a", true, "").unwrap();
        assert_eq!((n.status, n.attempts), (Status::Passed, 2));
        assert!(s.gateable("a").is_err());
        assert!(s.park("a", "x").is_err());
        assert!(s.pin("a", "d", &[]).is_err());
        assert!(s.forget("a").is_err());
    }

    #[test]
    fn the_same_fingerprint_climbs_the_ladder() {
        let mut s = pinned("a");
        let says = |s: &mut State, f: &str| s.record("a", false, f).unwrap().advice;
        assert!(says(&mut s, "x").contains("Fix what"));
        assert!(says(&mut s, "x").contains("fresh context"));
        assert!(says(&mut s, "x").contains("Split"));
        assert!(says(&mut s, "x").contains("Park it"));
        // A different failure starts over.
        let n = s.record("a", false, "y").unwrap();
        assert_eq!(n.repeats, 1);
    }

    #[test]
    fn many_attempts_say_split_even_when_the_failures_differ() {
        let mut s = pinned("a");
        let mut last = String::new();
        for i in 0..5 {
            last = s.record("a", false, &format!("f{i}")).unwrap().advice;
        }
        assert!(last.contains("Split"), "{last}");
    }

    #[test]
    fn the_pin_is_frozen_once_porting() {
        let mut s = pinned("a");
        s.pin("a", "other", &[]).unwrap();
        assert_eq!(s.unit["a"].pin.as_deref(), Some("other"));
        s.record("a", false, "x").unwrap();
        assert!(
            s.pin("a", "third", &[])
                .unwrap_err()
                .to_string()
                .contains("pinned")
        );
        assert_eq!(s.unit["a"].pin.as_deref(), Some("other"));
    }

    #[test]
    fn parking_needs_a_reason_and_unparking_goes_back() {
        let mut s = pinned("a");
        s.record("a", false, "x").unwrap();
        assert!(s.park("a", "  ").is_err());
        s.park("a", "needs a decision").unwrap();
        assert!(s.gateable("a").is_err());
        assert!(s.park("a", "again").is_err());
        assert_eq!(s.unpark("a").unwrap(), Status::Porting);
        s.park("b", "later").unwrap();
        assert_eq!(s.unpark("b").unwrap(), Status::Pending);
        assert!(!s.unit.contains_key("b"));
        assert!(s.unpark("b").is_err());
    }

    #[test]
    fn cycle_members_count_as_passed_or_parked() {
        let mut s = State::default();
        s.pin("a", "c", &["a".into(), "b".into()]).unwrap();
        s.record("a", true, "").unwrap();
        assert_eq!(s.passed().collect::<Vec<_>>(), ["a", "b"]);
    }
}
