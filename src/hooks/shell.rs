//! A shell command against the rules. A fence: it reads the words (`words.rs`), it does not run a
//! shell, so a script that writes the file, a path built from a variable, `find -exec` over a
//! pipe or a program that opens the file itself gets past it. The gate does not.

use super::guarded::{Protected, resolve};
use super::script;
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

/// The folder `git` works in: `cwd`, moved by each `-C`.
fn git_dir(words: &[String], cwd: &Path) -> (PathBuf, bool) {
    let mut dir = cwd.to_path_buf();
    let mut moved = false;
    let mut options = words.iter().skip_while(|w| base(w) != "git").skip(1);
    while let Some(w) = options.next() {
        match w.as_str() {
            "-C" => {
                if let Some(to) = options.next() {
                    dir = resolve(&dir, to);
                    moved = true;
                }
            }
            "-c" | "--git-dir" | "--work-tree" | "--namespace" => {
                options.next();
            }
            o if o.starts_with('-') => {}
            _ => break,
        }
    }
    (dir, moved)
}

/// The repository that holds `dir`.
fn repository(dir: &Path) -> Option<&Path> {
    dir.ancestors().find(|d| d.join(".git").exists())
}

/// Whether this `git` is seen to work in a repository that is not the project's. `sure` says
/// that the folder of the session can be followed through the command.
fn elsewhere(words: &[String], cwd: &Path, sure: bool, p: &Protected) -> bool {
    let told = |w: &String| w.starts_with("GIT_") || w == "--git-dir" || w == "--work-tree";
    if words.iter().any(told) {
        return false;
    }
    let (dir, moved) = git_dir(words, cwd);
    let written = words
        .windows(2)
        .any(|w| w[0] == "-C" && Path::new(&w[1]).is_absolute());
    (sure || (moved && written))
        && dir.is_dir()
        && !dir.starts_with(&p.root)
        && repository(&dir).is_some_and(|r| Some(r) != repository(&p.root))
}

/// `restore --staged` alone changes the index and no file.
fn index_only(sub: &str, rest: &[String]) -> bool {
    let options = || {
        rest.iter()
            .take_while(|w| *w != "--")
            .filter(|w| w.starts_with('-'))
    };
    sub == "restore"
        && options().any(|o| o == "--staged" || o == "-S")
        && options().all(|o| matches!(o.as_str(), "--staged" | "-S" | "--quiet" | "-q"))
}

/// What follows `riir` or `cargo-riir`, without the options and the folder of `--dir`.
fn riir_args(words: &[String]) -> Option<Vec<&str>> {
    let at = words
        .iter()
        .position(|w| base(w) == "riir" || base(w) == "cargo-riir")?;
    let mut rest = words[at + 1..].iter();
    let mut args = Vec::new();
    while let Some(w) = rest.next() {
        match w.as_str() {
            "--dir" => {
                rest.next();
            }
            o if o.starts_with('-') => {}
            // `cargo-riir riir …`, as cargo runs it.
            "riir" if args.is_empty() => {}
            word => args.push(word),
        }
    }
    Some(args)
}

/// The steps that are a person's whatever the state of the units: they take a pin back, write
/// down an answer in their name, or accept a difference.
fn persons_step(words: &[String]) -> Option<String> {
    let args = riir_args(words)?;
    let flag = |f: &str| words.iter().any(|w| w == f);
    if flag("--help") || flag("-h") {
        return None;
    }
    let step = match args.first().copied()? {
        "accept" => "accept",
        "diff" if flag("--accept") || words.iter().any(|w| w.starts_with("--accept=")) => {
            "diff --accept"
        }
        "unit" => match args.get(1).copied()? {
            "reopen" => "unit reopen",
            "answer" => "unit answer",
            "forget" if flag("--restart") => "unit forget --restart",
            _ => return None,
        },
        _ => return None,
    };
    Some(format!(
        "`riir {step}` is the person's step: it changes what the gate compares, or speaks for them. Show them the command and why, and let them run it"
    ))
}

fn git_verdict(words: &[String], cwd: &Path, sure: bool, p: &Protected) -> Option<String> {
    let (at, sub) = git_sub(words)?;
    let rest = &words[at + 1..];
    let flag = |f: &str| rest.iter().any(|w| w == f);
    if index_only(sub, rest) {
        return None;
    }
    let (dir, moved) = git_dir(words, cwd);
    let touches = rest.iter().any(|w| {
        (w == "." && !moved)
            || w == ":/"
            || paths(&dir, w)
                .iter()
                .any(|path| p.freezes(path) || p.in_corpus(path) || (moved && p.holds(path)))
    });
    // What has no path to name is about a repository: that of the project, or another.
    let by_path = matches!(sub, "checkout" | "restore" | "rm" | "mv") && touches;
    if !by_path && elsewhere(words, cwd, sure, p) {
        return None;
    }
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

/// While a unit is pinned or being ported, also what marks work as done.
fn riir_verdict(words: &[String]) -> Option<String> {
    if let Some(why) = persons_step(words) {
        return Some(why);
    }
    let sub = *riir_args(words)?.first()?;
    let updates = words.iter().any(|w| w == "--update-known");
    if sub == "ported" || updates {
        return Some(format!(
            "`riir {}` changes what the gate compares or marks work as done: only the gate does that, and a difference is accepted by the person",
            if updates { "diff --update-known" } else { sub }
        ));
    }
    None
}

/// `python3 -c "…"`, `node -e "…"`, `python3 - <<EOF`: code that names a frozen file and writes.
fn script_verdict(cmd: &Cmd, cwd: &Path, p: &Protected) -> Option<String> {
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
    script::writes(&text, cwd, p).then(|| {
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

fn simple(cmd: &Cmd, cwd: &Path, sure: bool, p: &Protected) -> Option<String> {
    let words = &cmd.words;
    if !words.first().is_some_and(|w| is(w, SHOWERS)) {
        let plain = git_verdict(words, cwd, sure, p).or_else(|| riir_verdict(words));
        if plain.is_some() {
            return plain;
        }
    }
    write_verdict(words, cwd, p)
        .or_else(|| find_verdict(words, cwd, p))
        .or_else(|| redirect_verdict(cmd, cwd, p))
        .or_else(|| script_verdict(cmd, cwd, p))
}

/// Every simple command of `command`, also those a shell, `eval` or `$(…)` runs, with the folder
/// it runs in. The first that `judge` refuses.
fn walk(
    command: &str,
    mut cwd: PathBuf,
    depth: usize,
    judge: &dyn Fn(&Cmd, &Path) -> Option<String>,
) -> Option<String> {
    if depth > 4 {
        return None;
    }
    for cmd in parse(command) {
        if let Some(why) = judge(&cmd, &cwd) {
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
            .find_map(|t| walk(&t, cwd.clone(), depth + 1, judge));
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

/// Whether the folder each part of `command` runs in can be read off its text: no subshell, no
/// pipe, and no `cd` to somewhere that only the shell knows.
fn followed(command: &str) -> bool {
    let unknown = |cmd: &Cmd| match cmd.words.as_slice() {
        [first, rest @ ..] if matches!(first.as_str(), "cd" | "pushd" | "popd") => rest
            .first()
            .is_none_or(|to| to.starts_with(['-', '$']) || to.contains(['*', '?'])),
        _ => false,
    };
    !command.contains(['(', '|', '`']) && !parse(command).iter().any(unknown)
}

pub fn verdict(command: &str, cwd: &Path, p: &Protected) -> Option<String> {
    let sure = followed(command);
    walk(command, cwd.to_path_buf(), 0, &|cmd, cwd| {
        simple(cmd, cwd, sure, p)
    })
}

/// `git checkout .` or `git restore .`, with nothing before it but `cd`, while the files of the
/// state are as the index has them: it writes back what they hold already.
fn restores_nothing_of(command: &str, cwd: &Path, state: &Protected) -> bool {
    let commands = parse(command);
    let Some((last, before)) = commands.split_last() else {
        return false;
    };
    let cd = |c: &Cmd| c.words.first().is_some_and(|w| w == "cd") && c.redirects.is_empty();
    let [git, sub, rest @ ..] = last.words.as_slice() else {
        return false;
    };
    let whole = rest
        .iter()
        .filter(|w| *w != "--")
        .all(|w| w == "." || w == ":/");
    if !before.iter().all(cd)
        || !last.subs.is_empty()
        || !last.redirects.is_empty()
        || git != "git"
        || !matches!(sub.as_str(), "checkout" | "restore")
        || !whole
    {
        return false;
    }
    let dir = before.iter().fold(cwd.to_path_buf(), |dir, c| {
        c.words.get(1).map_or(dir.clone(), |to| resolve(&dir, to))
    });
    // Nothing unstaged and nothing untracked: what is staged is what gets written back.
    std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(["status", "--porcelain", "--"])
        .args(&state.frozen)
        .output()
        .is_ok_and(|out| {
            let left = String::from_utf8_lossy(&out.stdout);
            out.status.success() && left.lines().all(|l| l.as_bytes().get(1) == Some(&b' '))
        })
}

/// With nothing pinned the rules can be edited, so only the steps that are a person's are
/// refused, and writing, moving, removing or restoring a file of `state`.
pub fn persons_only(command: &str, cwd: &Path, state: &Protected) -> Option<String> {
    let harmless = restores_nothing_of(command, cwd, state);
    walk(command, cwd.to_path_buf(), 0, &|cmd, cwd| {
        let words = &cmd.words;
        let shows = words.first().is_some_and(|w| is(w, SHOWERS));
        // Of git, only what changes files: stash, push or `--no-verify` are free here.
        let restores = !shows
            && !harmless
            && git_sub(words).is_some_and(|(_, sub)| {
                matches!(sub, "checkout" | "switch" | "restore" | "rm" | "mv")
            });
        let writes = restores
            .then(|| git_verdict(words, cwd, true, state))
            .flatten()
            .or_else(|| write_verdict(words, cwd, state))
            .or_else(|| redirect_verdict(cmd, cwd, state))
            .or_else(|| script_verdict(cmd, cwd, state));
        (!shows)
            .then(|| persons_step(words))
            .flatten()
            .or_else(|| writes.map(|_| super::guarded::BY_THE_TOOL.to_string()))
    })
}

/// The places `command` goes: the folder each of its commands runs in, after a literal `cd`, and
/// what its words and redirections name, such as the folder of `--dir`. In a repository with
/// several projects the session need not be in the one a command reaches.
pub fn reaches(command: &str, cwd: &Path) -> Vec<PathBuf> {
    let found = std::cell::RefCell::new(Vec::new());
    walk(command, cwd.to_path_buf(), 0, &|cmd, cwd| {
        let mut found = found.borrow_mut();
        found.push(cwd.to_path_buf());
        for word in cmd.words.iter().chain(&cmd.redirects) {
            let name = word
                .split_once('=')
                .map_or(word.as_str(), |(_, value)| value);
            found.push(resolve(cwd, name));
        }
        None
    });
    found.into_inner()
}
