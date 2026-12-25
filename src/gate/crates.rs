//! The build rules of the crates that are not the project's root: the members of its workspace and
//! the path dependencies that are inside it. A `build.rs` there runs in `cargo build`, and clippy
//! reads the `clippy.toml` next to a crate's manifest, so they are judged as the root's are.

use super::context::Context;
use super::project::cargo;
use crate::guard;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// What clippy reads from a crate's folder, or from the first folder above that has one.
const LINTS: &[&str] = &["clippy.toml", ".clippy.toml"];

/// Keys of a manifest under which a dependency can name a folder.
const DEPENDENCIES: &[&str] = &["dependencies", "dev-dependencies", "build-dependencies"];

/// What differs from the base in those files. `Err`: the base could not be read.
pub(super) fn changes(ctx: &Context) -> Result<Vec<String>, String> {
    let said = |e: anyhow::Error| format!("{e:#}");
    let mut out = Vec::new();
    for rel in rule_files(ctx) {
        if ctx.dir.join(&rel).exists() && !ctx.base.has(&rel).map_err(said)? {
            out.push(format!("{} did not exist at the base", rel.display()));
        } else {
            let changed = guard::changed(&ctx.base, &ctx.dir, &rel, &|_| false).map_err(said)?;
            out.extend(changed);
        }
    }
    Ok(out)
}

/// The files, relative to the project. Without a manifest that cargo can read there are none, and
/// `build` cannot pass either.
fn rule_files(ctx: &Context) -> BTreeSet<PathBuf> {
    let mut found = BTreeSet::new();
    let Ok(root) = ctx.dir.canonicalize() else {
        return found;
    };
    let args = [
        "metadata",
        "--no-deps",
        "--offline",
        "--format-version",
        "1",
    ];
    let out = cargo(&ctx.dir, &args, None);
    let json = out.text.lines().find(|l| l.starts_with('{'));
    let Some(metadata) = json.and_then(|l| serde_json::from_str::<Value>(l).ok()) else {
        return found;
    };
    let inside = |path: &str| {
        let real = Path::new(path).canonicalize().ok()?;
        real.strip_prefix(&root).map(Path::to_path_buf).ok()
    };
    // The root too: a virtual workspace has no package there, and may patch in a path.
    let mut next: Vec<PathBuf> = vec![PathBuf::new()];
    for package in metadata["packages"].as_array().into_iter().flatten() {
        let manifest = package["manifest_path"].as_str();
        next.extend(
            manifest
                .and_then(inside)
                .and_then(|m| Some(m.parent()?.to_path_buf())),
        );
        let paths = package["dependencies"].as_array().into_iter().flatten();
        next.extend(paths.filter_map(|d| inside(d["path"].as_str()?)));
        // A build script by another name.
        for target in package["targets"].as_array().into_iter().flatten() {
            let kinds = target["kind"].as_array().into_iter().flatten();
            if kinds.into_iter().any(|k| k == "custom-build") {
                found.extend(target["src_path"].as_str().and_then(inside));
            }
        }
    }
    // A path dependency that the workspace excludes has its own, which only its manifest names.
    let mut seen = BTreeSet::new();
    while let Some(folder) = next.pop() {
        if seen.insert(folder.clone()) {
            let manifest = std::fs::read_to_string(root.join(&folder).join("Cargo.toml"));
            if let Ok(table) = toml::from_str::<toml::Table>(&manifest.unwrap_or_default()) {
                next.extend(paths_of(&table).iter().filter_map(|p| {
                    let joined = root.join(&folder).join(p);
                    inside(joined.to_str()?)
                }));
            }
        }
    }
    // The root's own are in the list of the build rules.
    let below = |f: &&Path| !f.as_os_str().is_empty();
    for folder in &seen {
        if below(&folder.as_path()) {
            found.insert(folder.join("build.rs"));
        }
        for above in folder.ancestors().filter(below) {
            found.extend(LINTS.iter().map(|name| above.join(name)));
        }
    }
    found.remove(Path::new("build.rs"));
    // With `/` on every system, as the root's are named.
    found
        .into_iter()
        .map(|path| {
            let parts: Vec<_> = path.iter().map(|p| p.to_string_lossy()).collect();
            PathBuf::from(parts.join("/"))
        })
        .collect()
}

/// The `path` of each dependency of a manifest, those of one platform and patches included.
fn paths_of(manifest: &toml::Table) -> Vec<String> {
    let platforms = manifest
        .get("target")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(|t| t.values().filter_map(toml::Value::as_table));
    let patches = manifest
        .get("patch")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flat_map(|sources| sources.values().filter_map(toml::Value::as_table));
    std::iter::once(manifest)
        .chain(platforms)
        .flat_map(|t| DEPENDENCIES.iter().filter_map(|k| t.get(*k)?.as_table()))
        .chain(patches)
        .flat_map(|deps| deps.values())
        .filter_map(|d| d.get("path")?.as_str().map(str::to_string))
        .collect()
}
