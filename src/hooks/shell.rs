//! A shell command against the rules. A fence: it reads the words, it does not run a shell, so
//! `bash -c "…"` built at run time or a script that writes the file gets past it. The gate does not.

use super::guarded::{Protected, resolve};
use std::path::Path;

/// Words that write to, move or delete their arguments.
const WRITERS: &[&str] = &[
    "rm", "mv", "cp", "tee", "truncate", "install", "ln", "dd", "rsync", "chmod", "unlink", "shred",
];
/// What may change a file of the corpus: removing it, replacing it, editing it in place.
const DESTROYERS: &[&str] = &["rm", "mv", "truncate", "unlink", "shred", "rsync"];

fn segments(command: &str) -> Vec<Vec<String>> {
    let spaced = command
        .replace("&&", "\n")
        .replace("||", "\n")
        .replace([';', '|', '&'], "\n");
    spaced
        .lines()
        .map(|l| {
            l.split_whitespace()
                .map(|w| w.trim_matches(['"', '\'', '(', ')']).to_string())
                .filter(|w| !w.is_empty())
                .collect::<Vec<_>>()
        })
        .filter(|w: &Vec<String>| !w.is_empty())
        .collect()
}

/// The first word after `git` that is not an option or an option's value.
fn git_sub(words: &[String]) -> Option<(usize, &str)> {
    let at = words.iter().position(|w| w == "git")?;
    let mut i = at + 1;
    while let Some(w) = words.get(i) {
        match w.as_str() {
            "-C" | "-c" | "--git-dir" | "--work-tree" | "--namespace" => i += 2,
            o if o.starts_with('-') => i += 1,
            sub => return Some((i, sub)),
        }
    }
    None
}

fn riir_sub(words: &[String]) -> Option<&str> {
    let at = words
        .iter()
        .position(|w| w == "riir" || w.ends_with("cargo-riir"))?;
    words[at + 1..]
        .iter()
        .find(|w| !w.starts_with('-'))
        .map(String::as_str)
}

fn git_verdict(words: &[String], cwd: &Path, p: &Protected) -> Option<String> {
    let (at, sub) = git_sub(words)?;
    let rest = &words[at + 1..];
    let flag = |f: &str| rest.iter().any(|w| w == f);
    let touches = rest.iter().any(|w| {
        w == "." || w == ":/" || p.freezes(&resolve(cwd, w)) || p.in_corpus(&resolve(cwd, w))
    });
    match sub {
        "stash" => Some("`git stash` hides work and loses it on a pop: commit instead".into()),
        "reset" if flag("--hard") => Some("`git reset --hard` throws away work and the pinned cases: go back with a new commit, or park the unit".into()),
        "push" => Some("pushing is the person's call: the migration commits locally".into()),
        "clean" => Some("`git clean` deletes files that are not committed yet, such as new cases".into()),
        "checkout" | "restore" if touches => Some(format!("`git {sub}` of the rules, the cases or the whole tree: it would undo what the gate compares with")),
        _ if flag("--no-verify") || (sub == "commit" && flag("-n")) => {
            Some("`--no-verify` skips the project's checks: fix what they report".into())
        }
        _ => None,
    }
}

fn write_verdict(words: &[String], cwd: &Path, p: &Protected) -> Option<String> {
    let verb = words
        .iter()
        .find(|w| WRITERS.contains(&w.as_str()) || **w == "sed" || **w == "perl")?
        .as_str();
    let in_place = words
        .iter()
        .any(|w| w.starts_with("-i") || w == "--in-place");
    let editing = matches!(verb, "sed" | "perl") && in_place;
    for w in words {
        let name = w.trim_start_matches('>');
        if name.is_empty() || name.starts_with('-') {
            continue;
        }
        let path = resolve(cwd, name);
        let hit =
            p.freezes(&path) || (p.in_corpus(&path) && (DESTROYERS.contains(&verb) || editing));
        if hit && (WRITERS.contains(&verb) || editing) {
            return Some(format!(
                "`{verb}` on {name}: it is frozen while a unit is pinned (the rules, the cases and the original do not change; ask the person)"
            ));
        }
    }
    None
}

/// A redirection into a frozen file: `echo x > riir.toml`, `>>riir.toml`.
fn redirect_verdict(words: &[String], cwd: &Path, p: &Protected) -> Option<String> {
    for (i, w) in words.iter().enumerate() {
        let target = if w.starts_with('>') && !w.trim_start_matches('>').is_empty() {
            Some(w.trim_start_matches('>'))
        } else if w == ">" || w == ">>" {
            words.get(i + 1).map(String::as_str)
        } else {
            None
        };
        if let Some(t) = target
            && p.freezes(&resolve(cwd, t))
        {
            return Some(format!(
                "writing to {t}: it is frozen while a unit is pinned (ask the person)"
            ));
        }
    }
    None
}

fn riir_verdict(words: &[String]) -> Option<String> {
    let sub = riir_sub(words)?;
    let denied = matches!(sub, "accept" | "ported");
    let updates = words
        .iter()
        .any(|w| w == "--update-known" || w == "--accept" || w.starts_with("--accept="));
    if denied || updates {
        return Some(format!(
            "`riir {}` changes what the gate compares or marks work as done: only the gate does that, and a difference is accepted by the person",
            if updates {
                "diff --update-known/--accept"
            } else {
                sub
            }
        ));
    }
    None
}

pub fn verdict(command: &str, cwd: &Path, p: &Protected) -> Option<String> {
    segments(command).iter().find_map(|words| {
        git_verdict(words, cwd, p)
            .or_else(|| write_verdict(words, cwd, p))
            .or_else(|| redirect_verdict(words, cwd, p))
            .or_else(|| riir_verdict(words))
    })
}
