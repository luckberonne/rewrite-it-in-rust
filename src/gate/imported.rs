//! What the original imports, when the contract names its file and not its folder: an edit there
//! changes the answers that the port is compared with, like one of the file itself.

use super::context::Context;
use crate::contract;
use crate::next::Ports;
use crate::scan::{named_files, named_imports};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

#[derive(Default)]
pub(super) struct Edits {
    pub problems: Vec<String>,
    /// Edited to call the port, which is how a unit is connected: said, and no failure.
    pub connected: Vec<String>,
}

/// The edits since the base of what the original imports, other than those of `watched`.
pub(super) fn edits(
    ctx: &Context,
    watched: &[PathBuf],
    changed: &dyn Fn(&Path) -> Result<Option<String>, String>,
) -> Result<Edits, String> {
    let mut out = Edits::default();
    let importers = reached(ctx)?;
    let judged = |file: &str| watched.iter().any(|w| Path::new(file).starts_with(w));
    let mut gone = Vec::new();
    let mut ports = None;
    for (file, by) in importers.iter().filter(|(f, _)| !judged(f)) {
        let Some(what) = changed(Path::new(file))? else {
            continue;
        };
        if !ctx.dir.join(file).exists() {
            gone.push((file, by, what));
            continue;
        }
        let ports = ports.get_or_insert_with(|| Ports::of(&ctx.dir));
        if ports.called_by(&ctx.dir, file) {
            out.connected.push(format!(
                "{file} calls the port now, and the original imports it"
            ));
        } else {
            out.problems
                .push(format!("{what}, and the original imports it"));
        }
    }
    for (file, by, what) in gone {
        // Its place is taken by the port when what imported it calls the port.
        let ports = ports.get_or_insert_with(|| Ports::of(&ctx.dir));
        if by.iter().any(|i| ports.called_by(&ctx.dir, i)) {
            out.connected.push(format!(
                "{file} is gone, and what imported it calls the port"
            ));
        } else {
            out.problems
                .push(format!("{what}, and the original imports it"));
        }
    }
    Ok(out)
}

/// The files of the base that the original's file reaches by its imports, each with what imports
/// it. Empty for an original that does not run.
fn reached(ctx: &Context) -> Result<BTreeMap<String, BTreeSet<String>>, String> {
    let said = |e: anyhow::Error| format!("{e:#}");
    let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    if ctx.recorded() {
        return Ok(found);
    }
    // A submodule holds other people's code, and may not be checked out.
    let all = ctx.base.own_files().map_err(said)?;
    let command = std::fs::read_to_string(&ctx.contract)
        .ok()
        .and_then(|t| contract::raw(&t).ok()?.diff.old);
    let mut left = named_files(&ctx.dir, &command.unwrap_or_default());
    let original = ctx.req.original.as_ref().or(ctx.keys.original.as_ref());
    if let Some(original) = original {
        let path = original.strip_prefix(&ctx.dir).unwrap_or(original);
        let path = path.to_string_lossy().replace('\\', "/");
        left.push(path.trim_start_matches("./").to_string());
    }
    left.retain(|f| all.contains(f));
    let mut seen: BTreeSet<String> = left.iter().cloned().collect();
    while let Some(from) = left.pop() {
        let Some(text) = ctx.base.read(Path::new(&from)).map_err(said)? else {
            continue;
        };
        let targets = named_imports::targets(&named_imports::code(&text, &from), &from);
        let targets: BTreeSet<String> = targets.into_iter().collect();
        for file in &all {
            if *file != from && targets.iter().any(|t| finds(t, file, &from)) {
                found.entry(file.clone()).or_default().insert(from.clone());
                if seen.insert(file.clone()) {
                    left.push(file.clone());
                }
            }
        }
    }
    Ok(found)
}

/// Is `file` what `from` gets when it imports `target`? One that only ends the same, in a folder
/// that is not above `from`, is another.
fn finds(target: &str, file: &str, from: &str) -> bool {
    if !named_imports::names(target, file) {
        return false;
    }
    let stem = named_imports::without_ending(file);
    let folder = [stem]
        .into_iter()
        .chain(stem.strip_suffix("/__init__"))
        .chain(stem.strip_suffix("/index"))
        .find_map(|s| s.strip_suffix(target));
    let folder = folder.unwrap_or_default().trim_end_matches('/');
    let above = |folder: &str| {
        folder.is_empty()
            || from
                .strip_prefix(folder)
                .is_some_and(|r| r.starts_with('/'))
    };
    above(folder)
        || ["src", "lib", "include"].iter().any(|own| {
            folder.strip_suffix(own).is_some_and(|f| {
                (f.is_empty() || f.ends_with('/')) && above(f.trim_end_matches('/'))
            })
        })
}

#[cfg(test)]
mod tests {
    use super::finds;

    #[test]
    fn an_import_finds_the_files_beside_and_above() {
        for (target, file, from) in [
            ("helpers", "legacy/helpers.py", "legacy/tool.py"),
            ("pkg/a", "src/pkg/a.py", "src/pkg/main.py"),
            ("pkg", "src/pkg/__init__.py", "src/pkg/main.py"),
            ("js/b", "js/b/index.js", "js/app.js"),
            ("hex.h", "include/hex.h", "src/hex.c"),
            ("Foo/Bar", "lib/Foo/Bar.pm", "bin/tool.pl"),
        ] {
            assert!(finds(target, file, from), "{from}: {target} is {file}");
        }
        for (target, file, from) in [
            ("utils", "tests/utils.py", "legacy/tool.py"),
            ("a", "legacy2/a.py", "legacy/tool.py"),
            ("json", "legacy/myjson.py", "legacy/tool.py"),
        ] {
            assert!(!finds(target, file, from), "{from}: {target} is no {file}");
        }
    }
}
