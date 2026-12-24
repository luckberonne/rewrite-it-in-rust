//! `plan -o FILE`: create the file, or update the plan that is already there.

use super::{Keep, PlanOptions, by_hand, cell, merge, render_keeping};
use crate::scan::ScanReport;
use anyhow::{Context, Result, bail};
use std::collections::HashSet;
use std::path::Path;

/// Writes the plan to `out` and returns what to tell the user about their own work in it.
/// `force` replaces the file instead of merging.
pub fn write(r: &ScanReport, opts: &PlanOptions, out: &Path, force: bool) -> Result<Vec<String>> {
    let previous = if force { None } else { read(out)? };
    let mut keep = Keep {
        by_hand: previous
            .as_deref()
            .map(|old| by_hand::kept(old, r, opts.path))
            .unwrap_or_default(),
        ..Keep::default()
    };
    let fresh = render_keeping(r, opts, &keep);
    let Some(old) = previous else {
        save(out, &merge::stamp(&fresh, &fresh))?;
        return Ok(Vec::new());
    };
    if !merge::is_plan(&old) {
        bail!(
            "{} exists and does not look like a plan: not overwriting it (--force replaces it)",
            out.display()
        );
    }
    keep.listed = merge::touched(&old, &fresh);
    let fresh = render_keeping(r, opts, &keep);
    let mut units: HashSet<String> = r.units.iter().map(|u| cell(&u.id)).collect();
    units.extend(keep.by_hand.iter().map(|(id, _)| id.clone()));
    let merged = merge::merge(&old, &fresh, &units);
    save(out, &merged.text)?;

    let mut notes = vec![format!(
        "Updated the plan that was there: {} ticked box(es), {} edit(s) or line(s) of yours kept.",
        merged.ticked, merged.kept
    )];
    if !merged.gone.is_empty() {
        notes.push(format!(
            "No longer found by the scan: {}.",
            merged.gone.join(", ")
        ));
    }
    Ok(notes)
}

fn read(out: &Path) -> Result<Option<String>> {
    match std::fs::read_to_string(out) {
        Ok(text) => Ok(Some(text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e).with_context(|| {
            format!(
                "cannot read {} to keep what is in it (--force replaces it)",
                out.display()
            )
        }),
    }
}

/// Writes through a temporary file, so that an interrupted run cannot leave half a plan.
fn save(out: &Path, text: &str) -> Result<()> {
    let failed = || format!("cannot write {}", out.display());
    // Write to what a symlink points at, and keep the link.
    let target = std::fs::canonicalize(out).unwrap_or_else(|_| out.to_path_buf());
    let old = std::fs::metadata(&target).ok();
    let dangling = old.is_none() && out.is_symlink();
    // `/dev/stdout` and pipes cannot be renamed over, and a link to a file to come has to stay one.
    if dangling || old.as_ref().is_some_and(|m| !m.is_file()) {
        return std::fs::write(&target, text).with_context(failed);
    }
    let mut name = target.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".riir-{}.tmp", std::process::id()));
    let temporary = target.with_file_name(name);
    let written = std::fs::write(&temporary, text)
        .and_then(|()| match &old {
            Some(m) => std::fs::set_permissions(&temporary, m.permissions()),
            None => Ok(()),
        })
        .and_then(|()| std::fs::rename(&temporary, &target));
    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    written.with_context(failed)
}
