//! `--record`: the only thing the gate writes, and only when it passes.

use super::context::Request;
use crate::ported;
use anyhow::{Result, bail};
use std::path::PathBuf;

/// A unit to register as ported: the original files and the Rust path that replaces them.
#[derive(Debug, Clone)]
pub struct Unit {
    pub originals: Vec<PathBuf>,
    pub to: PathBuf,
}

/// Fail before the checks run, not after ten minutes of them, when the unit cannot be written.
pub(super) fn validate(req: &Request) -> Result<()> {
    let Some(unit) = &req.record else {
        return Ok(());
    };
    for file in &unit.originals {
        if !file.is_file() {
            bail!(
                "--record: {} is not a file of the original (name the files, one by one)",
                file.display()
            );
        }
    }
    if !unit.to.exists() {
        bail!(
            "--record: the Rust path {} does not exist",
            unit.to.display()
        );
    }
    Ok(())
}

/// Register the unit. The text says what was written, for the report.
pub(super) fn register(req: &Request) -> Result<Option<String>> {
    let Some(unit) = &req.record else {
        return Ok(None);
    };
    let (rust, count, replaced) = ported::register(&req.dir, &unit.originals, &unit.to)?;
    let verb = if replaced { "updated" } else { "added" };
    Ok(Some(format!(
        "{verb} {rust} in {}: {count} original file(s)",
        ported::FILE
    )))
}
