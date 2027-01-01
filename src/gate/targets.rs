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
use std::process::Command;
use std::sync::LazyLock;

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

/// The builds whose output the contract names, or whose profile a script that `new` runs does. The
/// usual one when there is none.
pub(super) fn built(ctx: &Context) -> Vec<Profile> {
    let mut said = Vec::new();
    let contract = std::fs::read_to_string(&ctx.contract).unwrap_or_default();
    if let Ok(table) = contract.parse::<toml::Table>() {
        texts(&toml::Value::Table(table), &mut said);
    }
    let own = own_profiles(&ctx.dir);
    let mut found = profiles(&said, &own, &is_platform);
    let command = new(ctx).unwrap_or_default();
    let scripts: Vec<String> = crate::scan::named_files(&ctx.dir, &command)
        .iter()
        .filter_map(|script| std::fs::read_to_string(ctx.dir.join(script)).ok())
        .collect();
    // A platform there may be one of several that it knows, and not be installed: what it runs is
    // old only if somebody built for that one here.
    let here = |name: &str| ctx.dir.join("target").join(name).is_dir() && is_platform(name);
    found.extend(profiles(&scripts, &own, &here));
    if found.is_empty() {
        found.insert(Profile::default());
    }
    found.into_iter().collect()
}

/// The profiles that the workspace of `dir` adds to cargo's own.
fn own_profiles(dir: &Path) -> Vec<String> {
    let mut own = Vec::new();
    for folder in dir.ancestors() {
        let mut workspace = false;
        for file in ["Cargo.toml", ".cargo/config.toml"] {
            let text = std::fs::read_to_string(folder.join(file)).unwrap_or_default();
            let table = text.parse::<toml::Table>().unwrap_or_default();
            workspace |= table.contains_key("workspace");
            let found = table.get("profile").and_then(|p| p.as_table());
            own.extend(found.into_iter().flat_map(|p| p.keys().cloned()));
        }
        if workspace {
            break;
        }
    }
    own
}

/// Whether rustc knows a platform of that name.
fn is_platform(name: &str) -> bool {
    static KNOWN: LazyLock<String> = LazyLock::new(|| {
        let out = Command::new("rustc")
            .args(["--print", "target-list"])
            .output();
        out.map_or_else(
            |_| String::new(),
            |o| String::from_utf8_lossy(&o.stdout).into_owned(),
        )
    });
    KNOWN.lines().any(|l| l == name)
}

/// From texts that have `target/release/port`, `target/<platform>/<profile>/port`…; `own` are the
/// profiles of the project.
fn profiles(said: &[String], own: &[String], platform: &dyn Fn(&str) -> bool) -> BTreeSet<Profile> {
    let flag = |folder: &str| match folder {
        "debug" => Some(Vec::new()),
        "release" => Some(vec!["--release".to_string()]),
        // Their output goes to the folders above.
        "dev" | "test" | "bench" => None,
        _ => own
            .iter()
            .any(|p| p == folder)
            .then(|| vec!["--profile".to_string(), folder.to_string()]),
    };
    let mut found = BTreeSet::new();
    for text in said {
        let text = text.replace('\\', "/");
        for (at, mark) in text.match_indices("target/") {
            let before = text[..at].chars().next_back();
            // `-Ltarget/release` names it, and `my-target/dist` does not.
            let whole = !before.is_some_and(|c| c.is_alphanumeric() || "_-.".contains(c));
            let rest = &text[at + mark.len()..];
            let of_path = |c: char| c.is_ascii_alphanumeric() || "_-+./".contains(c);
            let end = rest.find(|c| !of_path(c)).unwrap_or(rest.len());
            let mut parts = rest[..end].split('/');
            let first = parts.next().unwrap_or_default();
            if let Some(flags) = flag(first).filter(|_| whole || first == "release") {
                found.insert(Profile { flags });
            } else if whole
                && let Some(mut flags) = parts.next().and_then(flag)
                && platform(first)
            {
                flags.extend(["--target".to_string(), first.to_string()]);
                found.insert(Profile { flags });
            }
        }
    }
    found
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

/// The words of a command, and those of a command inside it: `sh -c 'exec target/debug/port'`.
fn words(command: &str) -> Vec<String> {
    let command = match cfg!(windows) {
        true => command.replace('\\', "/"),
        false => command.to_string(),
    };
    let outer = shell_words(&command);
    let inner = outer
        .iter()
        .filter(|w| w.contains(char::is_whitespace))
        .flat_map(|w| shell_words(w));
    inner.collect::<Vec<_>>().into_iter().chain(outer).collect()
}

/// `PORT=target/debug/port`, `{root}/target/debug/port;`.
fn path_in(word: &str) -> &str {
    let path = word.rsplit_once('=').map_or(word, |(_, p)| p);
    let path = path.strip_prefix("{root}/").unwrap_or(path);
    path.trim_end_matches(';')
}

/// Whether the command puts a program that is made in the place of `file`: `cp target/debug/port
/// target/debug/app && …`, or into its folder.
fn is_copy(dir: &Path, command: &str, file: &Path, is_made: &dyn Fn(&str) -> bool) -> bool {
    let words = words(command);
    let copies = |w: &String| {
        let name = w.rsplit('/').next().unwrap_or(w);
        matches!(name, "cp" | "mv" | "ln" | "install" | "copy")
    };
    let place = |w: &String| {
        let path = path_in(w);
        on_disk(dir, path).is_some_and(|p| p == file)
            || dir.join(path).canonicalize().ok().as_deref() == file.parent()
    };
    let starts = words.iter().enumerate().filter(|(_, w)| copies(w));
    starts.into_iter().any(|(i, _)| {
        let mut of_it: Vec<&String> = Vec::new();
        for word in &words[i + 1..] {
            if matches!(word.as_str(), "&&" | "||" | ";" | "|" | "&") {
                break;
            }
            of_it.push(word);
            if word.ends_with(';') {
                break;
            }
        }
        let from = of_it.iter().position(|w| is_made(path_in(w)));
        from.is_some_and(|from| of_it[from + 1..].iter().any(|w| place(w)))
    })
}

/// The programs and libraries of `target/` that `command` names and that are there.
fn named(dir: &Path, own: &[String], command: &str) -> Vec<String> {
    let mut out = Vec::new();
    for word in words(command) {
        let path = path_in(&word);
        let mut parts: Vec<&str> = path.split('/').collect();
        parts.pop();
        if parts.last() == Some(&"examples") {
            parts.pop();
        }
        // In the folder of a profile: not what a tool keeps in another one.
        let profile = parts.pop().unwrap_or_default();
        let of_cargo = ["debug", "release"].contains(&profile) || own.iter().any(|p| p == profile);
        if of_cargo
            && parts.iter().rev().take(2).any(|p| *p == "target")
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
    let before = std::fs::read_to_string(&ctx.contract)
        .ok()
        .and_then(|t| contract::raw(&t).ok()?.diff.before)
        .unwrap_or_default();
    let command = format!("{before} ; {new}");
    let named = named(&ctx.dir, &own_profiles(&ctx.dir), &command);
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
    let is_made = |n: &str| on_disk(&ctx.dir, n).is_some_and(|f| made.contains(&f));
    let old = named.iter().find(|n| {
        let copy = |f: PathBuf| is_copy(&ctx.dir, &command, &f, &is_made);
        !is_made(n) && !on_disk(&ctx.dir, n).is_some_and(copy)
    })?;
    let why = format!(
        "`{old}` is there but `cargo build` does not make it: it may not be the code you have"
    );
    Some(
        Check::not_checked(id, why.clone())
            .fix("name in `new` a program that `cargo build` makes in the project's folder: not an example, and in a workspace one of its `default-members`")
            .facts([why]),
    )
}

/// `cargo run`, with or without a toolchain and options in between, anywhere in the command.
fn runs_cargo(command: &str) -> bool {
    let words = words(command);
    let cargo = |w: &String| {
        let name = w.rsplit('/').next().unwrap_or(w);
        matches!(name, "cargo" | "cargo.exe")
    };
    let subcommand = |after: &[String]| {
        let mut after = after.iter();
        while let Some(word) = after.next() {
            match word.as_str() {
                "--config" | "--color" | "-C" | "-Z" => {
                    after.next();
                }
                w if w.starts_with(['-', '+']) => {}
                w => return matches!(w, "run" | "r"),
            }
        }
        false
    };
    let at = words.iter().enumerate().filter(|(_, w)| cargo(w));
    at.into_iter().any(|(i, _)| subcommand(&words[i + 1..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MUSL: &str = "x86_64-unknown-linux-musl";

    fn of(text: &str) -> Vec<String> {
        let own = ["dist", "dev"].map(String::from);
        let found = profiles(&[text.to_string()], &own, &|p| p == MUSL);
        found.iter().map(|p| p.flags.join(" ")).collect()
    }

    #[test]
    fn the_builds_are_those_that_the_contract_runs() {
        for release in [
            "./target/release/port {}",
            "..\\target\\release\\port.exe",
            "PATH=target/release:$PATH port {}",
            "cc -Ltarget/release x.c",
            "sh -c '{ target/release/port; }'",
        ] {
            assert_eq!(of(release), ["--release"], "{release}");
        }
        assert_eq!(of("{root}/target/debug/port"), [""]);
        assert_eq!(of("target/dist/port"), ["--profile dist"]);
        assert_eq!(
            of(&format!("target/{MUSL}/release/port")),
            [format!("--release --target {MUSL}")]
        );
        assert_eq!(of("target/debug/a && target/release/b"), ["", "--release"]);
        for none in [
            "cargo run --",
            "target/wheels/x",
            "my-target/dist/x",
            "build/target/app/release/nope.txt",
            "target/<triple>/release",
            "target/${TARGET}/release",
        ] {
            assert!(of(none).is_empty(), "{none}");
        }
    }

    #[test]
    fn cargo_run_is_found_among_its_options() {
        for run in [
            "cargo run -q --",
            "RUST_LOG=x cargo +nightly --quiet run",
            "cargo --color never run",
            "cargo riir http --file {} -- cargo run -q",
            "sh -c 'exec cargo run -q -- \"$@\"' x {}",
        ] {
            assert!(runs_cargo(run), "{run}");
        }
        for other in [
            "cargo riir http -- target/debug/run",
            "target/debug/cargo-port run",
            "cargo build -q && ./target/debug/port run {}",
        ] {
            assert!(!runs_cargo(other), "{other}");
        }
    }
}
