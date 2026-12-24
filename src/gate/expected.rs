//! The files of expected output that the tests read. Editing one changes what a test checks and
//! none of its text, so one that the base had must still be as it was. New ones are fine.

use super::context::Context;
use crate::guard;
use std::path::{Component, Path};

/// Folders that hold what tests read: cargo's, Go's habit, and where snapshot tools write.
const FOLDERS: &[&str] = &["tests", "testdata", "snapshots"];

/// Rust sources are not data: the text of the tests in them is compared on its own.
fn is_expected_output(file: &Path) -> bool {
    file.extension().is_none_or(|e| e != "rs")
        && file.parent().is_some_and(|folder| {
            folder
                .components()
                .any(|c| matches!(c, Component::Normal(n) if FOLDERS.iter().any(|f| n == *f)))
        })
}

/// One line for each such file of the base that was edited or is gone. Read after the tests ran,
/// so a test that writes over what it compares with is seen too.
pub(super) fn changed(ctx: &Context) -> Result<Vec<String>, String> {
    let said = |e: anyhow::Error| format!("{e:#}");
    let held = ctx.base.files(Path::new(".")).map_err(said)?;
    let mut out = Vec::new();
    for file in held.unwrap_or_default() {
        if !is_expected_output(&file) {
            continue;
        }
        if let Some(what) = guard::changed(&ctx.base, &ctx.dir, &file, &|_| false).map_err(said)? {
            out.push(format!("{what}: a file the tests may read, review it"));
        }
    }
    Ok(out)
}
