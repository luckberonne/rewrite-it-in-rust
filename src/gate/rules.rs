//! The rules an agent could edit to get green: the contract, the cases, and everything the
//! verdict leans on. Each is read at the base commit, never only in the working tree.

use super::Check;
use super::context::Context;
use crate::guard::{self, Base, Way};
use crate::ported::{self, Ported};
use std::path::{Path, PathBuf};

/// The contract, its cases and corpus, the known failures: `cargo riir guard`.
pub(super) fn guard(ctx: &Context) -> Check {
    let verdict = match guard::check(&ctx.contract, &Base::Commit(ctx.base.commit.clone())) {
        Ok(v) => v,
        Err(e) => {
            let e = format!("{e:#}");
            let fix = if e.contains("git submodule update") {
                UNREAD
            } else {
                "the base must have a riir.toml: pin the cases in a commit before porting"
            };
            return Check::not_checked("guard", e).fix(fix);
        }
    };
    if verdict.holds() {
        let mut pass = Check::pass(
            "guard",
            format!("the contract is no weaker than {}", ctx.base_name()),
        );
        if !verdict.notes.is_empty() {
            let n = verdict.notes.len();
            pass.reason
                .push_str(&format!("; {n} note(s) on what was not compared, listed"));
        }
        return pass.listed(verdict.notes);
    }
    let lines: Vec<String> = verdict
        .findings
        .iter()
        .map(|f| format!("{}: {}", f.key, f.what))
        .collect();
    Check::fail(
        "guard",
        format!(
            "{} change(s) make the contract check less: {}",
            lines.len(),
            lines[0]
        ),
    )
    .fix(undo(&verdict.findings))
    .facts(lines.clone())
    .details(lines)
}

/// How to undo the findings, the file first: the summary cuts a long line. A file of the port's
/// side is not to be undone, and is said apart.
fn undo(findings: &[guard::Finding]) -> String {
    let (kept, files): (Vec<_>, Vec<_>) = findings
        .iter()
        .filter_map(|f| f.file.as_ref())
        .partition(|f| f.1 == Way::Keep);
    let port = kept.first().map(|(path, _)| {
        format!(
            "keep `{}`: it is the port's side of the comparison and was to be complete before the pin, so a person takes the change (commit it and run `gate --base <that commit>`; a unit: `unit reopen`)",
            path.display()
        )
    });
    // What `git status` may settle comes before what has to be put back.
    let first = files.iter().find(|f| f.1 == Way::Refresh).or(files.first());
    let how = first.map(|(path, way)| {
        let path = path.display();
        match way {
            Way::Remove => format!("remove `{path}`"),
            Way::Refresh => format!(
                "`git status`, then gate again (it records an unchanged file); else `git checkout <base> -- {path}`"
            ),
            Way::Restore | Way::Keep => format!("`git checkout <base> -- {path}`"),
        }
    });
    let rest = files.len() + kept.len() < findings.len();
    let Some(how) = how else {
        return match port {
            Some(port) if rest => format!("{port}; undo the rest in riir.toml"),
            Some(port) => port,
            None => "undo them with `git checkout <base> -- riir.toml`; a difference worth keeping needs a person".into(),
        };
    };
    let more = if files.len() > 1 {
        ", the same for the other files listed"
    } else {
        ""
    };
    let contract = if rest {
        "; undo the rest in riir.toml"
    } else {
        ""
    };
    let port = port.map_or_else(String::new, |port| format!("; {port}"));
    format!(
        "{how}{more}{contract}; to keep it, a person commits it and runs `gate --base <that commit>` (a unit: `unit reopen`){port}"
    )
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

/// What is outside the repository is in no commit, so nothing can say that it did not change.
const OUTSIDE: &str = "put a copy of the original in a folder of the project's repository (for example `legacy/`), name it in `[gate] original` and `old`, commit it, and pin the cases at that commit or a later one";

const UNREAD: &str =
    "make git able to read the pinned commit here, as the reason says, and run the gate again";

/// The original's sources, `riir.ported.toml` and the build's own rules, against the base.
pub(super) fn sources(ctx: &Context) -> Check {
    let mut problems = Vec::new();
    for rel in watched(ctx) {
        match changed(ctx, &rel) {
            Ok(None) => {}
            Ok(Some(what)) => problems.push(what),
            Err(e) => {
                let fix = if e.contains("outside the repository") {
                    OUTSIDE
                } else {
                    UNREAD
                };
                return Check::not_checked("sources", e).fix(fix);
            }
        }
    }
    let imported = super::imported::edits(ctx, &watched(ctx), &|rel| changed(ctx, rel));
    let connected = match imported {
        Ok(found) => {
            problems.extend(found.problems);
            found.connected
        }
        Err(e) => return Check::not_checked("sources", e).fix(UNREAD),
    };
    match super::crates::changes(ctx) {
        Ok(found) => problems.extend(found),
        Err(e) => return Check::not_checked("sources", e).fix(UNREAD),
    }
    problems.extend(other_original(ctx));
    problems.extend(newcomers(ctx));
    problems.extend(ported_units(ctx));
    problems.extend(lints(ctx));
    problems.extend(super::manifest::changes(ctx));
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
        if !connected.is_empty() {
            reason.push_str(&format!(
                "; {} file(s) that the original imports call the port now, listed: there it is compared with itself",
                connected.len()
            ));
        }
        return Check::pass("sources", reason).listed(new.into_iter().chain(connected));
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

/// `--original` pointing somewhere else than the contract's `[gate] original`: the audit would
/// look for the original's code in the port against a program that is not the original.
fn other_original(ctx: &Context) -> Vec<String> {
    let (Some(given), Some(named)) = (&ctx.req.original, &ctx.keys.original) else {
        return Vec::new();
    };
    let clean = |p: &Path| -> PathBuf {
        let full = std::path::absolute(ctx.dir.join(p)).unwrap_or_else(|_| p.to_path_buf());
        full.components()
            .filter(|c| !matches!(c, std::path::Component::CurDir))
            .collect()
    };
    // `--original` is relative to where the gate runs, the contract's key to the project.
    let given_here = std::path::absolute(given).unwrap_or_else(|_| given.clone());
    if clean(given) == clean(named) || clean(&given_here) == clean(named) {
        return Vec::new();
    }
    vec![format!(
        "--original {} is not the original of the contract ([gate] original = {})",
        given.display(),
        named.display()
    )]
}

/// The folders of the original: what a file added there can shadow. A single file's own folder
/// counts unless it is the project's.
fn original_folders(ctx: &Context) -> Vec<PathBuf> {
    let named = ctx
        .req
        .original
        .clone()
        .or_else(|| ctx.keys.original.clone());
    let Some(path) = named.map(|p| relative(&ctx.dir, &ctx.dir, &p)) else {
        return Vec::new();
    };
    let path = through_links(ctx, path);
    if ctx.dir.join(&path).is_dir() {
        return vec![path];
    }
    match path.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => vec![parent.to_path_buf()],
        _ => Vec::new(),
    }
}

/// The folder or file itself, when the base had a link to it at `path`.
fn through_links(ctx: &Context, path: PathBuf) -> PathBuf {
    match ctx.base.follow(&path) {
        Ok(Some(real)) => real,
        _ => path,
    }
}

/// What a run of the original leaves in its folder, and what a tool puts in a project.
fn is_generated(name: &str) -> bool {
    name.starts_with('.')
        || matches!(name, "__pycache__" | "node_modules" | "target")
        || [".pyc", ".pyo", ".class", ".o"]
            .iter()
            .any(|e| name.ends_with(e))
}

/// Whether a file of that name can be found by name by what runs the original: a module, a script,
/// a header, a build file. Logs, editor leftovers, coverage data and the binaries a C original is
/// built into are not: a run of the original or of its build leaves them and nothing loads them.
fn is_loadable(name: &str) -> bool {
    const BUILD: &[&str] = &[
        "Makefile",
        "makefile",
        "GNUmakefile",
        "CMakeLists.txt",
        "package.json",
    ];
    const SOURCE: &[&str] = &[
        "py", "pyc", "pyo", "pyw", "pth", "pyd", "js", "mjs", "cjs", "node", "rb", "pm", "pl",
        "php", "lua", "sh", "bash", "zsh", "c", "h", "cc", "cpp", "cxx", "hpp", "hh", "mk",
    ];
    // A shared library is loaded by name only with a name of the interpreter's own (`json.cpython-312-x86_64-linux-gnu.so`).
    let extension_module =
        name.ends_with(".so") && (name.contains(".cpython-") || name.contains(".abi3."));
    BUILD.contains(&name)
        || extension_module
        || name
            .rsplit_once('.')
            .is_some_and(|(_, e)| SOURCE.contains(&e))
}

/// Files under `dir` that are not generated, relative to the project.
fn present(root: &Path, dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(root.join(dir)) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_generated(&name) {
            continue;
        }
        let path = dir.join(&name);
        match entry.file_type() {
            Ok(t) if t.is_dir() => present(root, &path, out),
            // A package is a folder, and a link to one is found by its name as well.
            Ok(t) if t.is_symlink() && root.join(&path).is_dir() => out.push(path),
            Ok(_) if is_loadable(&name) => out.push(path),
            Ok(_) => {}
            Err(_) => {}
        }
    }
}

/// A file that the original's folder did not have: the original imports modules by name, and a
/// `json.py` or `collections.py` next to it is found before the library. It can record every
/// answer of the original for the port to read.
fn newcomers(ctx: &Context) -> Vec<String> {
    let mut out = Vec::new();
    for folder in original_folders(ctx) {
        let Ok(Some(was)) = ctx.base.files(&folder).map(|f| f.or(Some(Vec::new()))) else {
            continue;
        };
        let mut now = Vec::new();
        present(&ctx.dir, &folder, &mut now);
        out.extend(
            now.into_iter()
                .filter(|f| !was.contains(f))
                .map(|f| format!("{} is new in the original's folder: a module there shadows what the original imports", f.display())),
        );
    }
    out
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
    // A source that grew is fine, a rule that appeared is not.
    if is_rule(rel) && ctx.dir.join(rel).exists() && !ctx.base.has(rel).map_err(said)? {
        return Ok(Some(format!("{} did not exist at the base", rel.display())));
    }
    // An original that is the whole project shares it with the port.
    let root = is_root(rel);
    guard::changed(&ctx.base, &ctx.dir, rel, &|file| root && port_owned(file)).map_err(said)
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
        walk(&ctx.dir.join(through_links(ctx, rel.clone())), &mut files);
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

/// The files under a folder, not the hidden ones nor the caches. A file path gives nothing, and a
/// link is itself, not what it leads to.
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
        if path.is_dir() && !path.is_symlink() {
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
