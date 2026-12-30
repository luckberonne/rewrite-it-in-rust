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
    /// The files of a unit that only the plan names, as they were when it was pinned: another name
    /// in the plan does not make it another unit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// The files the unit had when it was pinned: a port may delete them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub sources: Vec<String>,
    /// Whether the gate that passed it saw the program reach it (`next` looks again).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub in_use: Option<bool>,
    /// The pins a person gave up to correct the cases or the driver, and why. The gate shows them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reopened: Vec<Reopened>,
}

impl Entry {
    /// Whether the unit has one of `files`.
    pub fn has_any(&self, files: &[String]) -> bool {
        files
            .iter()
            .any(|f| self.files.contains(f) || self.sources.contains(f))
    }
}

/// A pin that a person took back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reopened {
    pub pin: String,
    pub reason: String,
}

/// Something only the person can decide, kept until they answer: the session that asked may be gone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Question {
    /// The unit it is about, if it is about one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unit: Option<String>,
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub answer: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct State {
    #[serde(default)]
    pub unit: BTreeMap<String, Entry>,
    /// In the order they were asked: the number of a question is its place, from 1.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub question: Vec<Question>,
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
///
/// The time of the file is when the work was last judged, or when there was none to judge: the
/// `Stop` hook looks for edits after it. Only `pin` and `gate --unit` are that; see `note`.
pub fn update<T>(dir: &Path, change: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
    let path = dir.join(FILE);
    let _lock = Lock::take(&path)?;
    let mut state = load(dir)?;
    let out = change(&mut state)?;
    let body = toml::to_string(&state)?;
    write_atomic(&path, &format!("{HEADER}\n{body}"))?;
    Ok(out)
}

/// `update` for what is not an attempt, such as a question: the file keeps its time, or edits made
/// before it would never be judged.
pub fn note<T>(dir: &Path, change: impl FnOnce(&mut State) -> Result<T>) -> Result<T> {
    let path = dir.join(FILE);
    update(dir, |s| {
        let time = std::fs::metadata(&path).and_then(|m| m.modified()).ok();
        Ok((change(s)?, time))
    })
    .map(|(out, time)| {
        if let Some(time) = time {
            // Without it the hook judges less, and `gate --unit` still has the last word.
            let _ = std::fs::File::options()
                .write(true)
                .open(&path)
                .and_then(|f| f.set_modified(time));
        }
        out
    })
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
    pub fn pin(
        &mut self,
        id: &str,
        commit: &str,
        members: &[String],
        files: &[String],
    ) -> Result<()> {
        match self.unit.get(id).map(|e| e.status) {
            None | Some(Status::Pending | Status::Pinned) => {}
            Some(Status::Porting) => bail!(
                "{id} is being ported: its cases stay as they were pinned, or the port could pick its own. \
                 To start over, `cargo riir unit forget {id}` (the person decides that)"
            ),
            Some(Status::Passed) => bail!("{id} already passed the gate: nothing to pin"),
            Some(Status::Parked) => bail!("{id} is parked: `cargo riir unit unpark {id}` first"),
        }
        self.refuse_held(id, files)?;
        let reopened = self.unit.get(id).map(|e| e.reopened.clone());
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
                files: files.to_vec(),
                sources: Vec::new(),
                in_use: None,
                reopened: reopened.unwrap_or_default(),
            },
        );
        Ok(())
    }

    /// Refuses a unit with a file that another one holds.
    pub fn refuse_held(&self, id: &str, files: &[String]) -> Result<()> {
        if let Some((other, file)) = self.holder(id, files) {
            bail!(
                "`{file}` is already in {other}, which is {}: another name in the plan does not make it another unit. Go on with {other}; a person who wants other rules for it takes its pin back: `cargo riir unit reopen {other} --reason \"…\"`",
                self.status(other)
            );
        }
        Ok(())
    }

    /// Another unit whose rules are frozen and that has one of `files`.
    fn holder<'a>(&'a self, id: &str, files: &'a [String]) -> Option<(&'a str, &'a str)> {
        self.unit
            .iter()
            .filter(|(other, e)| {
                other.as_str() != id && e.pin.is_some() && e.status != Status::Passed
            })
            .find_map(|(other, e)| {
                let file = files.iter().find(|f| e.files.contains(f))?;
                Some((other.as_str(), file.as_str()))
            })
    }

    /// A person takes the pin back, to correct the cases or the driver: the unit is pending again
    /// and is pinned and gated like the first time, also when it had passed. Pinning again holds
    /// the rules to those of the units that still stand passed.
    /// Returns the gate runs that the unit had taken under that pin: the count starts again.
    pub fn reopen(&mut self, id: &str, reason: &str) -> Result<u32> {
        if reason.trim().is_empty() {
            bail!(
                "say what was wrong: `cargo riir unit reopen {id} --reason \"…\"` (the gate shows it)"
            );
        }
        let Some(e) = self.unit.get_mut(id) else {
            bail!(
                "{id} is not pinned: change its cases and its driver, there is nothing to reopen"
            );
        };
        let (Status::Pinned | Status::Porting | Status::Passed, Some(pin)) =
            (e.status, e.pin.take())
        else {
            bail!(
                "{id} is {}: only a unit that is pinned, being ported or passed is reopened",
                e.status
            );
        };
        e.reopened.push(Reopened {
            pin,
            reason: reason.trim().to_string(),
        });
        e.status = Status::Pending;
        let taken = std::mem::take(&mut e.attempts);
        e.repeats = 0;
        e.fingerprint = None;
        e.in_use = None;
        Ok(taken)
    }

    /// The units that were reopened and are not pinned again, with what was wrong.
    pub fn reopened(&self) -> impl Iterator<Item = (&str, &Entry)> {
        self.unit
            .iter()
            .filter(|(id, _)| self.is_reopened(id))
            .map(|(id, e)| (id.as_str(), e))
    }

    /// Every unit whose pin was taken back and that has not passed since, whatever it is now:
    /// pending, pinned, being ported or parked. Nothing recorded before counts for it.
    pub fn unproven(&self) -> impl Iterator<Item = (&str, &Entry)> {
        self.unit
            .iter()
            .filter(|(_, e)| e.status != Status::Passed && !e.reopened.is_empty())
            .map(|(id, e)| (id.as_str(), e))
    }

    /// The unit was reopened and is not pinned again yet: it goes before any other.
    pub fn is_reopened(&self, id: &str) -> bool {
        self.unit
            .get(id)
            .is_some_and(|e| e.status == Status::Pending && !e.reopened.is_empty())
    }

    /// Keep a question. The number it gets, or the one it had if it was already waiting.
    pub fn ask(&mut self, unit: Option<&str>, text: &str) -> Result<usize> {
        let text = text.trim();
        if text.is_empty() {
            bail!(
                "the question is empty: write it as the person will read it, with the options they have"
            );
        }
        let same = |q: &Question| q.answer.is_none() && q.text == text && q.unit.as_deref() == unit;
        if let Some(n) = self.question.iter().position(same) {
            return Ok(n + 1);
        }
        self.question.push(Question {
            unit: unit.map(String::from),
            text: text.to_string(),
            answer: None,
        });
        Ok(self.question.len())
    }

    /// Write down what the person said. An answer is not replaced: a new question is asked.
    pub fn answer(&mut self, number: usize, text: &str) -> Result<()> {
        if text.trim().is_empty() {
            bail!("the answer is empty");
        }
        let total = self.question.len();
        let Some(q) = number.checked_sub(1).and_then(|n| self.question.get_mut(n)) else {
            bail!(
                "there is no question {number}: {total} were asked (`cargo riir next --resume` lists them)"
            );
        };
        if let Some(was) = &q.answer {
            bail!("question {number} was answered: {was}. If that changed, ask a new one");
        }
        q.answer = Some(text.trim().to_string());
        Ok(())
    }

    /// Does the unit wait for the person?
    pub fn waits_for_an_answer(&self, id: &str) -> bool {
        self.question
            .iter()
            .any(|q| q.answer.is_none() && q.unit.as_deref().is_none_or(|u| u == id))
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
            format!("commit the port with {FILE}, then `cargo riir next` says what is left.")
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

    /// The ids of the entries that passed (a cycle is under its first module).
    pub fn passed_leads(&self) -> impl Iterator<Item = &str> {
        self.unit
            .iter()
            .filter(|(_, e)| e.status == Status::Passed)
            .map(|(id, _)| id.as_str())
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
                        files: Vec::new(),
                        sources: Vec::new(),
                        in_use: None,
                        reopened: Vec::new(),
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
        if back == Status::Pending && e.reopened.is_empty() {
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
        s.pin(id, "abc", &[], &[]).unwrap();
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
        assert!(s.pin("a", "d", &[], &[]).is_err());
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
        s.pin("a", "other", &[], &[]).unwrap();
        assert_eq!(s.unit["a"].pin.as_deref(), Some("other"));
        s.record("a", false, "x").unwrap();
        assert!(
            s.pin("a", "third", &[], &[])
                .unwrap_err()
                .to_string()
                .contains("pinned")
        );
        assert_eq!(s.unit["a"].pin.as_deref(), Some("other"));
    }

    #[test]
    fn a_file_of_a_pinned_unit_is_not_pinned_under_another_name() {
        let mut s = State::default();
        let files = ["bin/a.pl".to_string()];
        s.pin("a", "abc", &[], &files).unwrap();
        for change in [
            |_: &mut State| (),
            |s: &mut State| s.park("a", "later").unwrap(),
        ] {
            change(&mut s);
            let why = s.pin("b", "def", &[], &files).unwrap_err().to_string();
            assert!(why.contains("already in a"), "{why}");
        }
        s.unpark("a").unwrap();
        s.pin("a", "def", &[], &files).unwrap();
        s.reopen("a", "wrong cases").unwrap();
        s.pin("b", "def", &[], &files).unwrap();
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
        s.pin("a", "c", &["a".into(), "b".into()], &[]).unwrap();
        s.record("a", true, "").unwrap();
        assert_eq!(s.passed().collect::<Vec<_>>(), ["a", "b"]);
    }

    #[test]
    fn a_pin_is_taken_back_with_a_reason_also_after_a_pass() {
        let mut s = pinned("a");
        s.record("a", false, "x").unwrap();
        assert!(s.reopen("a", " ").is_err());
        assert!(s.reopen("b", "why").is_err());
        s.reopen("a", "the driver printed a path").unwrap();
        assert!(s.is_reopened("a") && s.in_flight().is_empty());
        assert!(s.gateable("a").is_err() && s.reopen("a", "again").is_err());
        s.pin("a", "def", &[], &[]).unwrap();
        assert!(!s.is_reopened("a"));
        // What it was pinned at before stays in the file.
        assert_eq!(s.unit["a"].reopened[0].pin, "abc");
        assert_eq!(s.unit["a"].attempts, 0);
        s.pin("b", "def", &[], &[]).unwrap();
        s.record("a", true, "").unwrap();
        // Another unit passed with the same contract: the usual case.
        s.reopen("a", "its driver was wrong").unwrap();
        s.reopen("b", "the driver").unwrap();
        assert!(s.is_reopened("a") && s.is_reopened("b"));
        assert_eq!(s.passed().count(), 0);
    }

    #[test]
    fn a_question_waits_for_one_answer() {
        let mut s = pinned("a");
        assert_eq!(s.ask(Some("a"), "Keep the bug?").unwrap(), 1);
        assert_eq!(s.ask(Some("a"), " Keep the bug? ").unwrap(), 1);
        assert_eq!(s.ask(None, "Which crate?").unwrap(), 2);
        assert!(s.ask(None, " ").is_err());
        s.answer(1, "yes").unwrap();
        assert!(
            s.answer(1, "no").is_err() && s.answer(3, "x").is_err() && s.answer(0, "x").is_err()
        );
        // One about no unit in particular holds them all.
        assert!(s.waits_for_an_answer("a"));
        s.answer(2, "regex").unwrap();
        assert!(!s.waits_for_an_answer("a"));
        let back: State = toml::from_str(&toml::to_string(&s).unwrap()).unwrap();
        assert_eq!(back.question, s.question);
    }
}
