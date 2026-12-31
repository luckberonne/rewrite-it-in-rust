//! What the contract runs from `target/`, and whether `cargo build` makes it. A program that some
//! other build left there is not the code that is being judged.

use super::Check;
use super::context::Context;
use super::features;
use super::project::build_all;
use crate::contract;
use crate::options::shell_words;
use serde_json::Value;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// One way to call `cargo build`.
#[derive(Debug, Default, PartialEq, Eq, PartialOrd, Ord, Clone)]
pub(super) struct Profile {
    pub flags: Vec<String>,
}

/// Every text of the contract, without its comments.
fn texts(value: &toml::Value, out: &mut Vec<String>) {
    match value {
        toml::Value::String(s) => out.push(s.clone()),
        toml::Value::Array(all) => all.iter().for_each(|v| texts(v, out)),
        toml::Value::Table(all) => all.iter().for_each(|(_, v)| texts(v, out)),
        _ => {}
    }
}

/// The command for the port.
fn new(ctx: &Context) -> Option<String> {
    let text = std::fs::read_to_string(&ctx.contract).ok()?;
    contract::raw(&text).ok()?.diff.new
}

/// The builds whose output the contract names, or a script that `new` runs does. The usual one
/// when there is none.
pub(super) fn built(ctx: &Context) -> Vec<Profile> {
    let mut said = Vec::new();
    let contract = std::fs::read_to_string(&ctx.contract).unwrap_or_default();
    if let Ok(table) = contract.parse::<toml::Table>() {
        texts(&toml::Value::Table(table), &mut said);
    }
    let command = new(ctx).unwrap_or_default();
    for script in crate::scan::named_files(&ctx.dir, &command) {
        said.extend(std::fs::read_to_string(ctx.dir.join(script)).ok());
    }
    let manifest = std::fs::read_to_string(ctx.dir.join("Cargo.toml")).unwrap_or_default();
    let manifest = manifest.parse::<toml::Table>().unwrap_or_default();
    let own: Vec<&str> = manifest
        .get("profile")
        .and_then(|p| p.as_table())
        .map_or_else(Vec::new, |p| p.keys().map(String::as_str).collect());
    profiles(&said, &own)
}

/// From texts that have `target/release/port`, `target/<platform>/<profile>/port`…; `own` are the
/// profiles of Cargo.toml.
fn profiles(said: &[String], own: &[&str]) -> Vec<Profile> {
    let flag = |folder: &str| match folder {
        "debug" => Some(Vec::new()),
        "release" => Some(vec!["--release".to_string()]),
        // Their output goes to the folders above.
        "dev" | "test" | "bench" => None,
        _ => own
            .contains(&folder)
            .then(|| vec!["--profile".to_string(), folder.to_string()]),
    };
    let mut found = BTreeSet::new();
    for text in said {
        let text = text.replace('\\', "/");
        for (at, mark) in text.match_indices("target/") {
            let before = text[..at].chars().next_back();
            if before.is_some_and(|c| c.is_alphanumeric() || "_-.".contains(c)) {
                continue;
            }
            let rest = &text[at + mark.len()..];
            let end = rest.find(|c: char| c.is_whitespace() || "\"'`;|&()".contains(c));
            let mut parts = rest[..end.unwrap_or(rest.len())].split('/');
            let first = parts.next().unwrap_or_default();
            if let Some(flags) = flag(first) {
                found.insert(Profile { flags });
            } else if let Some(mut flags) = parts.next().and_then(flag) {
                flags.extend(["--target".to_string(), first.to_string()]);
                found.insert(Profile { flags });
            }
        }
    }
    if found.is_empty() {
        found.insert(Profile::default());
    }
    found.into_iter().collect()
}

/// From `cargo build --message-format json`: what was copied out of `deps/`, which cargo does for
/// the packages of the workspace and for no dependency. Only of these kinds, when given.
pub(super) fn made(messages: &str, kinds: Option<&[&str]>) -> Vec<PathBuf> {
    messages
        .lines()
        .filter_map(|l| serde_json::from_str::<Value>(l).ok())
        .filter(|m| m["reason"] == "compiler-artifact")
        .filter(|m| {
            let found = m["target"]["kind"].as_array();
            kinds.is_none_or(|kinds| {
                found.is_some_and(|k| k.iter().any(|k| kinds.iter().any(|w| k == w)))
            })
        })
        .filter_map(|m| m["filenames"].as_array().cloned())
        .flatten()
        .filter_map(|f| f.as_str().map(PathBuf::from))
        .filter(|f| {
            f.parent()
                .and_then(Path::file_name)
                .is_some_and(|d| d != "deps")
                && f.is_file()
        })
        .collect()
}

/// The programs and libraries of `target/` that `command` names and that are there.
fn named(dir: &Path, command: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in shell_words(command) {
        let path = word.replace('\\', "/");
        // `PORT=target/debug/port`, `{root}/target/debug/port`.
        let path = path.rsplit_once('=').map_or(&path[..], |(_, p)| p);
        let path = path.strip_prefix("{root}/").unwrap_or(path);
        let of_target = Path::new(path)
            .components()
            .any(|c| c.as_os_str() == "target");
        // In the folder of a profile, or in its `examples`: not what a tool keeps elsewhere.
        let folder = Path::new(path).parent().and_then(Path::file_name);
        let there = |folder: &str| {
            ["debug", "release", "examples"].contains(&folder)
                || Path::new(path)
                    .parent()
                    .and_then(Path::parent)
                    .and_then(Path::file_name)
                    .is_some_and(|up| up == "target")
        };
        if of_target
            && folder.and_then(|f| f.to_str()).is_some_and(there)
            && on_disk(dir, path).is_some()
        {
            out.push(path.to_string());
        }
    }
    out
}

fn on_disk(dir: &Path, path: &str) -> Option<PathBuf> {
    let there = |p: PathBuf| p.is_file().then(|| p.canonicalize().ok()).flatten();
    let exe = || {
        cfg!(windows)
            .then(|| there(dir.join(format!("{path}.exe"))))
            .flatten()
    };
    there(dir.join(path)).or_else(exe)
}

/// Why `diff` would judge something else than the code of the project, as a check that says it.
pub(super) fn not_the_code(ctx: &Context, id: &'static str) -> Option<Check> {
    let mut check = ctx.not_the_code().clone()?;
    check.id = id;
    Some(check)
}

/// What `not_the_code` says, for `diff`.
pub(super) fn look(ctx: &Context) -> Option<Check> {
    let id = "diff";
    let new = new(ctx)?;
    if !ctx.keys.features.is_empty() && runs_cargo(&new) {
        let why =
            "`new` runs `cargo run`, which builds the port again without the `features` of [gate]";
        return Some(
            Check::not_checked(id, why)
                .fix("write in `new` the path of the program (`target/debug/<name>`), in the commit that pins the cases: the gate builds it with the features and without them")
                .facts([why.to_string()]),
        );
    }
    let named = named(&ctx.dir, &new);
    if named.is_empty() {
        return None;
    }
    let features = features::flags(&ctx.keys.features);
    let out = build_all(ctx, "json", &features);
    if !out.ok {
        let e = out.error.unwrap_or_else(|| "see `cargo build`".into());
        return Some(Check::not_checked(
            id,
            format!("what `cargo build` makes could not be listed: {e}"),
        ));
    }
    let made: Vec<PathBuf> = made(&out.text, None)
        .iter()
        .filter_map(|f| f.canonicalize().ok())
        .collect();
    let old = named
        .into_iter()
        .find(|n| on_disk(&ctx.dir, n).is_some_and(|f| !made.contains(&f)))?;
    let why = format!(
        "`{old}` is there but `cargo build` does not make it: it may not be the code you have"
    );
    Some(
        Check::not_checked(id, why.clone())
            .fix("name in `new` a program that `cargo build` makes in the project's folder: not an example, and in a workspace one of its `default-members`")
            .facts([why]),
    )
}

/// `cargo run`, with or without a toolchain and options in between.
fn runs_cargo(command: &str) -> bool {
    let words = shell_words(command);
    let cargo = |w: &String| {
        let name = w.rsplit(['/', '\\']).next().unwrap_or(w);
        matches!(name, "cargo" | "cargo.exe")
    };
    let Some(at) = words.iter().position(cargo) else {
        return false;
    };
    words[at + 1..]
        .iter()
        .take_while(|w| *w != "--")
        .any(|w| w == "run" || w == "r")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: &str) -> Vec<String> {
        let found = profiles(&[text.to_string()], &["dist", "dev"]);
        found.iter().map(|p| p.flags.join(" ")).collect()
    }

    #[test]
    fn the_builds_are_those_that_the_contract_runs() {
        assert_eq!(of("./target/release/port {}"), ["--release"]);
        assert_eq!(of("{root}/target/debug/port"), [""]);
        assert_eq!(of("..\\target\\release\\port.exe"), ["--release"]);
        assert_eq!(of("target/dist/port"), ["--profile dist"]);
        let musl = "x86_64-unknown-linux-musl";
        assert_eq!(
            of(&format!("target/{musl}/release/port")),
            [format!("--release --target {musl}")]
        );
        assert_eq!(of("target/debug/a && target/release/b"), ["", "--release"]);
        for usual in ["cargo run --", "target/wheels/x", "my-target/release/x"] {
            assert_eq!(of(usual), [""], "{usual}");
        }
    }

    #[test]
    fn cargo_run_is_found_among_its_options() {
        assert!(runs_cargo("cargo run -q --"));
        assert!(runs_cargo("RUST_LOG=x cargo +nightly --quiet run"));
        assert!(!runs_cargo("cargo riir http -- target/debug/run"));
        assert!(!runs_cargo("target/debug/cargo-port run"));
    }
}
