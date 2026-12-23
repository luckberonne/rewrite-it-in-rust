//! Whether the originals of the ported units are what they were when each unit was ported.

use super::store::{Ported, Unit};
use crate::diff::same_but_line_endings;
use crate::sha256::sha256;
use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum State {
    Same,
    /// Only CRLF against LF: the same text, as git does on Windows. It does not fail the check.
    LineEndings,
    Changed,
    /// Moved, renamed or deleted, or not readable.
    Missing,
}

#[derive(Debug, Serialize)]
pub struct FileState {
    pub path: String,
    pub sha256: String,
    pub state: State,
}

#[derive(Debug, Serialize)]
pub struct UnitState {
    pub rust: String,
    /// The Rust side is not there any more: it moved, or the unit is gone.
    pub rust_missing: bool,
    pub originals: Vec<FileState>,
}

impl UnitState {
    /// Something to look at: an original changed or is gone, or the Rust side is.
    pub fn needs_review(&self) -> bool {
        self.rust_missing
            || self
                .originals
                .iter()
                .any(|f| matches!(f.state, State::Changed | State::Missing))
    }
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub units: Vec<UnitState>,
    pub holds: bool,
}

pub fn check(dir: &Path, ported: &Ported) -> Report {
    let units: Vec<UnitState> = ported.units.iter().map(|u| unit(dir, u)).collect();
    let holds = !units.iter().any(UnitState::needs_review);
    Report { units, holds }
}

fn unit(dir: &Path, unit: &Unit) -> UnitState {
    UnitState {
        rust: unit.rust.clone(),
        rust_missing: !dir.join(&unit.rust).exists(),
        originals: unit
            .originals
            .iter()
            .map(|(path, then)| FileState {
                path: path.clone(),
                sha256: then.clone(),
                state: file(dir, path, then),
            })
            .collect(),
    }
}

fn file(dir: &Path, path: &str, then: &str) -> State {
    let Ok(data) = std::fs::read(dir.join(path)) else {
        return State::Missing;
    };
    if sha256(&data) == then {
        State::Same
    } else if same_but_line_endings(&data, then) {
        State::LineEndings
    } else {
        State::Changed
    }
}
