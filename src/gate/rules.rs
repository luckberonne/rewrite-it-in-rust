//! The rules an agent could edit to get green: the contract, the cases, and everything the
//! verdict leans on. Each is read at the base commit, never only in the working tree.

use super::Check;
use super::context::Context;
use crate::guard::{self, Base};
use crate::ported::{self, Ported};
use std::path::{Path, PathBuf};

/// The contract, its cases and corpus, the known failures: `cargo riir guard`.
pub(super) fn guard(ctx: &Context) -> Check {
    let verdict = match guard::check(&ctx.contract, &Base::Ref(ctx.base.commit.clone())) {
        Ok(v) => v,
        Err(e) => {
            return Check::not_checked("guard", format!("{e:#}"))
                .fix("the base must have a riir.toml: pin the cases in a commit before porting");
        }
    };
    if verdict.holds() {
        return Check::pass(
            "guard",
            format!("the contract is no weaker than {}", ctx.base_name()),
        );
    }
    let lines: Vec<String> = verdict
        .findings
        .iter()
        .map(|f| format!("{}: {}", f.key, f.what))
        .collect();
    Check::fail("guard", format!("{} change(s) make the contract check less: {}", lines.len(), lines[0]))
        .fix("undo them with `git checkout <base> -- riir.toml`; a difference worth keeping needs a person")
        .facts(lines.clone())
        .details(lines)
}

/// Files that change what `cargo build`, clippy and the tests mean.
const BUILD_RULES: &[&str] = &[
    ".cargo/config.toml",
    ".cargo/config",
    "build.rs",
    "rust-toolchain.toml",
    "rust-toolchain",
    "clippy.toml",
    ".clippy.toml",
];

/// The original's sources, `riir.ported.toml` and the build's own rules, against the base.
pub(super) fn sources(ctx: &Context) -> Check {
    let mut problems = Vec::new();
    for rel in watched(ctx) {
        match changed(ctx, &rel) {
            Ok(None) => {}
            Ok(Some(what)) => problems.push(what),
            Err(e) => {
                return Check::not_checked("sources", e)
                    .fix("run the gate inside the git repository");
            }
        }
    }
    problems.extend(ported_units(ctx));
    problems.extend(lints(ctx));
    if problems.is_empty() {
        let new = new_files(ctx);
        let mut reason =
            "the original, riir.ported.toml and the build rules are as at the base".to_string();
        if !new.is_empty() {
            // Not a failure: a port may keep notes next to the original. But a file there can be
            // read by the original's code, so somebody should look.
            reason.push_str(&format!(
                "; {} new file(s) in the original's folder, listed",
                new.len()
            ));
        }
        return Check::pass("sources", reason).listed(new);
    }
    Check::fail("sources", format!("{} change(s) to what the verdict leans on: {}", problems.len(), problems[0]))
        .fix("put them back with `git checkout <base> -- <path>`; the original and the rules do not change in a port")
        .facts(problems.clone())
        .details(problems)
}

/// Paths relative to the project: the files the contract names as the original, the original's
/// folder, and the build rules.
fn watched(ctx: &Context) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = BUILD_RULES.iter().map(PathBuf::from).collect();
    if let Ok(opts) = crate::contract::load(&ctx.contract) {
        let dir = opts.dir.unwrap_or_else(|| ctx.dir.clone());
        paths.extend(opts.old_sources.iter().map(|p| relative(&dir, &ctx.dir, p)));
    }
    let original = ctx
        .req
        .original
        .clone()
        .or_else(|| ctx.keys.original.clone());
    paths.extend(original.map(|p| relative(&ctx.dir, &ctx.dir, &p)));
    if let Some(line) = &ctx.keys.original_tests {
        paths.extend(suite_files(ctx, line));
    }
    paths
}

/// The files that the command running the original's own tests names: a script or a config
/// outside the original's folder, edited while the command stays the same, changes what runs.
/// The port's own files (Rust sources, manifests) are not the suite, and folders are not listed.
fn suite_files(ctx: &Context, line: &str) -> Vec<PathBuf> {
    line.split_whitespace()
        .map(|t| t.trim_matches(['"', '\'']))
        .filter(|t| !t.starts_with('-') && ctx.dir.join(t).is_file())
        .map(Path::new)
        .filter(|p| {
            let ext = p.extension().and_then(|e| e.to_str());
            !matches!(ext, Some("rs" | "lock")) && p.file_name() != Some("Cargo.toml".as_ref())
        })
        .map(|p| relative(&ctx.dir, &ctx.dir, p))
        .collect()
}

fn relative(from: &Path, project: &Path, path: &Path) -> PathBuf {
    let full = if path.is_absolute() {
        path.to_path_buf()
    } else {
        from.join(path)
    };
    full.strip_prefix(project)
        .map(Path::to_path_buf)
        .unwrap_or(full)
}

/// What differs between the base and now at `rel`, a file or a folder. `None` when nothing.
/// Files that are new are not a change of the original; files that are gone or edited are.
fn changed(ctx: &Context, rel: &Path) -> Result<Option<String>, String> {
    let said = |e: anyhow::Error| format!("{e:#}");
    // `files` skips hidden folders such as `.cargo`: a single file is read by its name.
    let files = match ctx.base.files(rel).map_err(said)? {
        Some(files) => files,
        None => vec![rel.to_path_buf()],
    };
    let root = is_root(rel);
    for file in files {
        // An original that is the whole project shares it with the port.
        if root && port_owned(&file) {
            continue;
        }
        let was = ctx.base.read(&file).map_err(said)?;
        let now = std::fs::read(ctx.dir.join(&file)).ok();
        match (was, now) {
            (Some(was), Some(now)) if guard::same_content(&was, &now) => {}
            (Some(_), Some(_)) => {
                return Ok(Some(format!(
                    "{} was edited since the base",
                    file.display()
                )));
            }
            (Some(_), None) => return Ok(Some(format!("{} is gone", file.display()))),
            // A file the base lacked: a source that grew is fine, a rule that appeared is not.
            (None, Some(_)) if is_rule(&file) => {
                return Ok(Some(format!(
                    "{} did not exist at the base",
                    file.display()
                )));
            }
            (None, _) => {}
        }
    }
    Ok(None)
}

/// `original = "."`: the original's folder is the project's.
fn is_root(rel: &Path) -> bool {
    rel.components()
        .all(|c| matches!(c, std::path::Component::CurDir))
}

/// What a port writes in the project's own folder, which an original kept there does not own: Rust
/// sources, the manifest, the rules and the state.
fn port_owned(file: &Path) -> bool {
    let name = file.file_name().and_then(|n| n.to_str()).unwrap_or("");
    file.extension().is_some_and(|e| e == "rs")
        || matches!(
            name,
            "Cargo.toml" | "Cargo.lock" | "RIIR_PLAN.md" | ".gitignore"
        )
        || (name.starts_with("riir") && name.ends_with(".toml"))
        || file
            .components()
            .next()
            .is_some_and(|c| c.as_os_str() == "target")
}

/// Caches that the original's own tools fill when anyone runs it.
const CACHES: &[&str] = &["__pycache__", "node_modules", "target"];

/// Files in the original's folders that the base did not have: not a change of what it was, but
/// the original may load them, so the report lists them. Hidden files and caches are not new files.
fn new_files(ctx: &Context) -> Vec<String> {
    let mut found = Vec::new();
    for rel in watched(ctx) {
        let mut files = Vec::new();
        walk(&ctx.dir.join(&rel), &mut files);
        for file in files {
            let rel_file = file
                .strip_prefix(&ctx.dir)
                .map(Path::to_path_buf)
                .unwrap_or(file);
            let own = is_root(&rel) && port_owned(&rel_file);
            if !own && matches!(ctx.base.read(&rel_file), Ok(None)) {
                found.push(rel_file.display().to_string());
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// The files under a folder, not the hidden ones nor the caches. A file path gives nothing.
fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name.starts_with('.') || CACHES.contains(&name.as_str()) || name.ends_with(".pyc") {
            continue;
        }
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else {
            out.push(path);
        }
    }
}

fn is_rule(path: &Path) -> bool {
    BUILD_RULES.iter().any(|r| Path::new(r) == path)
}

/// A unit of `riir.ported.toml` that the base had must still be there, with the same originals.
fn ported_units(ctx: &Context) -> Vec<String> {
    let Ok(Some(bytes)) = ctx.base.read(Path::new(ported::FILE)) else {
        return Vec::new();
    };
    let Ok(before) = toml::from_str::<Ported>(&String::from_utf8_lossy(&bytes)) else {
        return vec![format!("{} at the base cannot be read", ported::FILE)];
    };
    let now = match Ported::load(&ctx.dir) {
        Ok(n) => n,
        Err(e) => return vec![format!("{e:#}")],
    };
    let mut out = Vec::new();
    for unit in &before.units {
        let Some(current) = now.units.iter().find(|u| u.rust == unit.rust) else {
            out.push(format!(
                "{}: the unit {} is no longer registered",
                ported::FILE,
                unit.rust
            ));
            continue;
        };
        for (file, hash) in &unit.originals {
            if current.originals.get(file) != Some(hash) {
                out.push(format!(
                    "{}: {file} is not recorded as the base had it ({})",
                    ported::FILE,
                    unit.rust
                ));
            }
        }
    }
    out
}

/// `[lints]` of Cargo.toml: turning a lint off is the cheapest way to a green clippy.
fn lints(ctx: &Context) -> Vec<String> {
    let table = |text: &str| {
        let v: toml::Value = toml::from_str(text).ok()?;
        let own = v.get("lints").cloned();
        let shared = v.get("workspace").and_then(|w| w.get("lints")).cloned();
        Some((own, shared))
    };
    let Ok(Some(was)) = ctx.base.read(Path::new("Cargo.toml")) else {
        return Vec::new();
    };
    let now = std::fs::read_to_string(ctx.dir.join("Cargo.toml")).unwrap_or_default();
    if table(&String::from_utf8_lossy(&was)) != table(&now) {
        return vec!["Cargo.toml: [lints] changed since the base".to_string()];
    }
    Vec::new()
}
