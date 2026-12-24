//! A shell command against the rules. A fence: it reads the words (`words.rs`), it does not run a
//! shell, so a script that writes the file, a path built from a variable, `find -exec` over a
//! pipe or a program that opens the file itself gets past it. The gate does not.

use super::guarded::{Protected, resolve};
use super::words::{Cmd, parse};
use std::path::{Path, PathBuf};

/// Words that write to, move or delete their arguments.
const WRITERS: &[&str] = &[
    "rm", "mv", "cp", "tee", "truncate", "install", "ln", "dd", "rsync", "chmod", "unlink", "shred",
];
/// Programs that edit a file in place with `-i`.
const EDITORS: &[&str] = &["sed", "perl", "ruby", "awk", "gawk"];
/// Programs that run the code they are given as text.
const INTERPRETERS: &[&str] = &[
    "python", "python3", "node", "nodejs", "perl", "ruby", "php", "deno", "bun", "lua", "pwsh",
];
const SHELLS: &[&str] = &["sh", "bash", "zsh", "dash", "ksh", "fish"];
/// Commands that only show their arguments: a `git stash` after them is text.
const SHOWERS: &[&str] = &[
    "echo", "printf", "grep", "rg", "ag", "cat", "man", "less", "which", "type", "head", "tail",
    "wc",
];
/// What a script that writes a file says, whatever the language.
const WRITES: &[&str] = &[
    "write", "unlink", "remove", "rename", "replace", "rmtree", "copy", "move", "truncate", "'w",
    "\"w", "'a'", "\"a\"", "sed -i", "tee ",
];

/// The program's name: no folder, no `.exe`.
fn base(word: &str) -> &str {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    name.strip_suffix(".exe").unwrap_or(name)
}

/// Is `word` one of `names`, or a version of one (`python3.12`)?
fn is(word: &str, names: &[&str]) -> bool {
    let b = base(word);
    names.iter().any(|n| {
        b == *n
            || b.strip_prefix(n)
                .is_some_and(|v| v.starts_with(|c: char| c.is_ascii_digit()))
    })
}

/// The first word after `git` that is not an option or an option's value.
fn git_sub(words: &[String]) -> Option<(usize, &str)> {
    let at = words.iter().position(|w| base(w) == "git")?;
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
        .position(|w| base(w) == "riir" || base(w) == "cargo-riir")?;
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
        w == "."
            || w == ":/"
            || paths(cwd, w)
                .iter()
                .any(|path| p.freezes(path) || p.in_corpus(path))
    });
    match sub {
        "stash" if matches!(rest.first().map(String::as_str), Some("list" | "show")) => None,
        "stash" => Some("`git stash` hides work and loses it on a pop: commit instead".into()),
        "reset" if flag("--hard") => Some("`git reset --hard` throws away work and the pinned cases: go back with a new commit, or park the unit".into()),
        "push" => Some("pushing is the person's call: the migration commits locally".into()),
        "clean" => Some("`git clean` deletes files that are not committed yet, such as new cases".into()),
        "checkout" | "switch" if flag("-f") || flag("--force") || flag("--discard-changes") => {
            Some(format!("`git {sub} --force` throws away what is not committed"))
        }
        "checkout" | "restore" | "rm" | "mv" if touches => Some(format!("`git {sub}` of the rules, the cases or the whole tree: it would undo what the gate compares with")),
        _ if flag("--no-verify") || (sub == "commit" && flag("-n")) => {
            Some("`--no-verify` skips the project's checks: fix what they report".into())
        }
        _ => None,
    }
}

/// What `name` can be from `cwd`: `*` and `?` in the last part are matched against the folder.
fn paths(cwd: &Path, name: &str) -> Vec<PathBuf> {
    if !name.contains(['*', '?']) {
        return vec![resolve(cwd, name)];
    }
    let (dir, pattern) = name.rsplit_once('/').unwrap_or((".", name));
    let regex = regex::escape(pattern)
        .replace("\\*", "[^/]*")
        .replace("\\?", "[^/]");
    let Ok(re) = regex::Regex::new(&format!("^{regex}$")) else {
        return Vec::new();
    };
    let folder = resolve(cwd, dir);
    let Ok(entries) = std::fs::read_dir(&folder) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter(|e| re.is_match(&e.file_name().to_string_lossy()))
        .map(|e| folder.join(e.file_name()))
        .collect()
}

/// The words of `args` that are not options.
fn operands(args: &[String]) -> Vec<&str> {
    args.iter()
        .map(String::as_str)
        .filter(|w| !w.starts_with('-'))
        .collect()
}

fn write_verdict(words: &[String], cwd: &Path, p: &Protected) -> Option<String> {
    let at = words
        .iter()
        .position(|w| is(w, WRITERS) || is(w, EDITORS))?;
    let verb = base(&words[at]);
    let args = &words[at + 1..];
    let operands = operands(args);
    let in_place = args.iter().any(|w| {
        (w.starts_with('-') && !w.starts_with("--") && w[1..].contains('i'))
            || w.starts_with("--in-place")
    });
    // Gone or changed in place: a case, a frozen file, or a folder that holds them.
    let spoils = |name: &str| {
        paths(cwd, name).iter().any(|path| {
            p.freezes(path) || p.in_corpus(path) || (verb != "truncate" && p.holds(path))
        })
    };
    // Written over: a frozen file, or a case that is there already (a new case is welcome).
    let overwrites = |name: &str| {
        paths(cwd, name).iter().any(|path| {
            p.freezes(path)
                || (p.in_corpus(path) && path.is_file())
                || (verb == "rsync" && p.holds(path))
        })
    };
    let hit = if is(verb, EDITORS) {
        in_place
            .then(|| operands.iter().find(|n| spoils(n)).copied())
            .flatten()
    } else {
        match verb {
            "rm" | "unlink" | "shred" | "truncate" => operands.iter().find(|n| spoils(n)).copied(),
            "mv" => {
                let (to, from) = operands.split_last().unwrap_or((&"", &[]));
                from.iter()
                    .find(|n| spoils(n))
                    .copied()
                    .or_else(|| overwrites(to).then_some(*to))
            }
            "tee" | "chmod" => operands.iter().find(|n| overwrites(n)).copied(),
            "dd" => args
                .iter()
                .filter_map(|w| w.strip_prefix("of="))
                .find(|n| overwrites(n)),
            _ => operands.last().filter(|n| overwrites(n)).copied(),
        }
    };
    hit.map(|name| {
        format!(
            "`{verb}` on {name}: it is frozen while a unit is pinned (the rules, the cases and the original do not change, and a case is never replaced; ask the person)"
        )
    })
}

/// `find … -delete` and `find … -exec rm`: the folders it walks must not hold what is frozen.
fn find_verdict(words: &[String], cwd: &Path, p: &Protected) -> Option<String> {
    if base(words.first()?) != "find" {
        return None;
    }
    let exec = words.iter().any(|w| w.starts_with("-exec"))
        && words
            .iter()
            .any(|w| is(w, &["rm", "mv", "unlink", "shred"]));
    if !exec && !words.iter().any(|w| w == "-delete") {
        return None;
    }
    let mut starts = words[1..]
        .iter()
        .take_while(|w| !w.starts_with(['-', '!', '(']));
    starts.find(|s| p.holds(&resolve(cwd, s))).map(|s| {
        format!("`find {s}` deleting what it finds would delete frozen files: name the files")
    })
}

/// A redirection into a frozen file or over a case: `echo x > riir.toml`, `>>riir.toml`.
fn redirect_verdict(cmd: &Cmd, cwd: &Path, p: &Protected) -> Option<String> {
    let files = cmd
        .redirects
        .iter()
        .filter(|t| !t.chars().all(|c| c.is_ascii_digit() || c == '-'));
    let mut hits = files.filter(|t| {
        paths(cwd, t)
            .iter()
            .any(|path| p.freezes(path) || (p.in_corpus(path) && path.is_file()))
    });
    hits.next().map(|t| {
        format!("writing to {t}: it is frozen while a unit is pinned, and a case is never replaced (ask the person)")
    })
}

fn riir_verdict(words: &[String]) -> Option<String> {
    let sub = riir_sub(words)?;
    let denied = matches!(sub, "accept" | "ported")
        || (sub == "unit" && words.iter().any(|w| w == "--restart" || w == "reopen"));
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

/// `python3 -c "…"`, `node -e "…"`, `python3 - <<EOF`: code that names a frozen file and writes.
fn script_verdict(cmd: &Cmd, p: &Protected) -> Option<String> {
    let at = cmd.words.iter().position(|w| is(w, INTERPRETERS))?;
    let args = &cmd.words[at + 1..];
    let inline = !cmd.heredoc.is_empty()
        || args
            .iter()
            .any(|w| matches!(w.as_str(), "-c" | "-e" | "-p" | "--eval" | "--print" | "-"));
    if !inline {
        return None;
    }
    let text = format!("{} {}", args.join(" "), cmd.heredoc);
    let name = p.names.iter().find(|n| text.contains(n.as_str()))?;
    WRITES.iter().any(|w| text.contains(w)).then(|| {
        format!("this script names {name} and writes: it is frozen while a unit is pinned. Use the Edit tool if it is yours to change, or ask the person")
    })
}

/// The text a shell is told to run: `bash -c "…"`.
fn shell_text(words: &[String]) -> Option<String> {
    let at = words.iter().position(|w| is(w, SHELLS))?;
    let rest = &words[at + 1..];
    let flag = rest
        .iter()
        .position(|w| w.starts_with('-') && !w.starts_with("--") && w[1..].contains('c'))?;
    rest.get(flag + 1).cloned()
}

fn simple(cmd: &Cmd, cwd: &Path, p: &Protected) -> Option<String> {
    let words = &cmd.words;
    if !words.first().is_some_and(|w| is(w, SHOWERS)) {
        let plain = git_verdict(words, cwd, p).or_else(|| riir_verdict(words));
        if plain.is_some() {
            return plain;
        }
    }
    write_verdict(words, cwd, p)
        .or_else(|| find_verdict(words, cwd, p))
        .or_else(|| redirect_verdict(cmd, cwd, p))
        .or_else(|| script_verdict(cmd, p))
}

fn checked(command: &str, mut cwd: PathBuf, p: &Protected, depth: usize) -> Option<String> {
    if depth > 4 {
        return None;
    }
    for cmd in parse(command) {
        if let Some(why) = simple(&cmd, &cwd, p) {
            return Some(why);
        }
        let eval = (cmd.words.first().map(String::as_str) == Some("eval"))
            .then(|| cmd.words[1..].join(" "));
        let inner = shell_text(&cmd.words)
            .into_iter()
            .chain(eval)
            .chain(cmd.subs.iter().cloned());
        let nested = inner
            .into_iter()
            .find_map(|t| checked(&t, cwd.clone(), p, depth + 1));
        if nested.is_some() {
            return nested;
        }
        if let [cd, dir, ..] = cmd.words.as_slice()
            && matches!(cd.as_str(), "cd" | "pushd")
            && !dir.starts_with(['-', '$'])
        {
            cwd = resolve(&cwd, dir);
        }
    }
    None
}

pub fn verdict(command: &str, cwd: &Path, p: &Protected) -> Option<String> {
    checked(command, cwd.to_path_buf(), p, 0)
}
