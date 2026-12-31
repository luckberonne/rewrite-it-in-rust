//! A shell command against the rules. A fence: it reads the words (`words.rs`), it does not run a
//! shell, so a script that writes the file, a path built from a variable, `find -exec` over a
//! pipe or a program that opens the file itself gets past it. The gate does not.

use super::guarded::{Protected, resolve};
use super::plain;
use super::repo::{elsewhere, git_dir, work_trees};
use super::script;
use super::words::{Cmd, parse, parse_flat};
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
pub(super) fn base(word: &str) -> &str {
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

/// Whether the options have the letter `wanted`, also among others (`-anm x`). The text after a
/// letter of `valued` is its value, in the same word or in the next one; one of `attached` has it
/// only in the same word (`-uno`).
fn has_short(options: &[String], wanted: char, valued: &str, attached: &str) -> bool {
    let mut words = options.iter().take_while(|w| *w != "--");
    while let Some(w) = words.next() {
        let Some(letters) = w.strip_prefix('-').filter(|l| !l.starts_with('-')) else {
            continue;
        };
        for (at, c) in letters.char_indices() {
            if c == wanted {
                return true;
            }
            if attached.contains(c) {
                break;
            }
            if valued.contains(c) {
                if at + c.len_utf8() == letters.len() {
                    words.next();
                }
                break;
            }
        }
    }
    false
}

/// `--no-verify` in any of the ways git takes it, or no hooks at all.
fn skips_checks(before: &[String], sub: &str, rest: &[String]) -> bool {
    let short = |w: &String| w.len() >= "--no-ver".len() && "--no-verify".starts_with(w.as_str());
    let options = || rest.iter().take_while(|w| *w != "--");
    let no_hooks = |w: &String| w.to_lowercase().contains("core.hookspath=");
    options().any(short)
        || (sub == "commit" && has_short(rest, 'n', "mFCct", "uS"))
        || (sub == "config" && sets_hooks_path(rest))
        || before.iter().any(no_hooks)
}

/// `git config core.hooksPath /dev/null`, and not a command that only shows it.
fn sets_hooks_path(rest: &[String]) -> bool {
    let words = operands(rest);
    let Some(at) = words
        .iter()
        .position(|w| w.eq_ignore_ascii_case("core.hookspath"))
    else {
        return false;
    };
    let unsets = |w: &String| w.starts_with("--unset") || w == "unset";
    words.len() > at + 1 || rest.iter().any(unsets)
}

/// The words of `git checkout` that name a branch and no path: the new one after `-b`, or one that
/// is there. Git refuses a name that is both.
fn is_branch(rest: &[String], at: usize, dir: &Path) -> bool {
    let after = |w: &String| matches!(w.as_str(), "-b" | "-B" | "--orphan");
    if at > 0 && after(&rest[at - 1]) {
        return true;
    }
    let first = rest.iter().position(|w| !w.starts_with('-')) == Some(at);
    first
        && !rest[..at].iter().any(|w| w == "--")
        && std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["show-ref", "--verify", "--quiet"])
            .arg(format!("refs/heads/{}", rest[at]))
            .output()
            .is_ok_and(|out| out.status.success())
}

fn git_verdict(words: &[String], cwd: &Path, sure: bool, p: &Protected) -> Option<String> {
    let (at, sub) = git_sub(words)?;
    let rest = &words[at + 1..];
    let flag = |f: &str| rest.iter().any(|w| w == f);
    if index_only(sub, rest) {
        return None;
    }
    let (dir, moved) = git_dir(words, cwd);
    // A folder brought back brings back the cases in it.
    let undoes = matches!(sub, "checkout" | "restore");
    // Paths are counted from the folder of git, and from a work tree that it is given.
    let trees = work_trees(words, &dir);
    let top = dir.ancestors().find(|d| d.join(".git").exists());
    let touches = rest.iter().enumerate().any(|(i, w)| {
        // `:/tests` is counted from the top of the repository.
        let from_top = top.and_then(|top| Some((top, w.strip_prefix(":/")?)));
        let (base, name) = from_top.unwrap_or((&dir, w));
        let at = |dir: &Path, holds: bool| {
            paths(dir, name, p)
                .iter()
                .any(|path| p.freezes(path) || p.in_corpus(path) || (holds && p.holds(path)))
        };
        (w == "." && !moved)
            || w == ":/"
            || (at(base, moved || undoes) || trees.iter().any(|t| at(t, true)))
                && !(sub == "checkout" && is_branch(rest, i, &dir))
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
        "clean" if flag("--dry-run") || has_short(rest, 'n', "e", "") => None,
        "clean" => Some("`git clean` deletes files that are not committed yet, such as new cases".into()),
        "checkout" | "switch" if flag("-f") || flag("--force") || flag("--discard-changes") => {
            Some(format!("`git {sub} --force` throws away what is not committed"))
        }
        "checkout" | "restore" | "rm" | "mv" if touches => Some(format!("`git {sub}` of the rules, the cases or the whole tree: it would undo what the gate compares with")),
        _ if skips_checks(&words[..at], sub, rest) => {
            Some("`--no-verify` skips the project's checks: fix what they report".into())
        }
        _ => None,
    }
}

/// What `name` can be from `cwd`: `*` and `?` are matched against the folders, and `**` stands for
/// all that is below one. Of what is below, only what matters to `p` is given.
fn paths(cwd: &Path, name: &str, p: &Protected) -> Vec<PathBuf> {
    if !name.contains(['*', '?']) {
        return vec![resolve(cwd, name)];
    }
    let (dir, pattern) = name.rsplit_once('/').unwrap_or((".", name));
    let regex = regex::escape(pattern)
        .replace("\\*", "[^/]*")
        .replace("\\?", "[^/]");
    let deep = dir == "**" || dir.ends_with("/**");
    let case = if deep { "(?i)" } else { "" };
    let Ok(re) = regex::Regex::new(&format!("{case}^{regex}$")) else {
        return Vec::new();
    };
    if deep {
        let above = dir.trim_end_matches("**");
        let start = match above.trim_end_matches('/') {
            "" if above.is_empty() => ".",
            "" => "/",
            start => start,
        };
        // `tests/*` may also be the file that is looked for.
        let itself = start.contains(['*', '?']);
        return paths(cwd, start, p)
            .iter()
            .flat_map(|start| below(start, itself, &re, p))
            .collect();
    }
    paths(cwd, dir, p)
        .iter()
        .filter_map(|folder| Some((folder, std::fs::read_dir(folder).ok()?)))
        .flat_map(|(folder, entries)| {
            entries
                .flatten()
                .filter(|e| re.is_match(&e.file_name().to_string_lossy()))
                .map(|e| folder.join(e.file_name()))
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Of what is below `start` with a name like `re`, what is frozen, a case, or a folder that holds
/// them. The rest of the tree is not walked: it can be large.
fn below(start: &Path, itself: bool, re: &regex::Regex, p: &Protected) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut add = |path: &Path| {
        let inside = path.starts_with(start) && (itself || path != start);
        let named = path
            .file_name()
            .is_some_and(|n| re.is_match(&n.to_string_lossy()));
        if inside && named {
            found.push(path.to_path_buf());
        }
    };
    for kept in p.frozen.iter().chain(&p.append_only) {
        kept.ancestors().for_each(&mut add);
        let mut left = vec![kept.clone()];
        while let Some(folder) = left.pop() {
            let Ok(entries) = std::fs::read_dir(&folder) else {
                continue;
            };
            for e in entries.flatten() {
                let path = e.path();
                add(&path);
                if e.file_type().is_ok_and(|t| t.is_dir()) {
                    left.push(path);
                }
            }
        }
    }
    found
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
        paths(cwd, name, p).iter().any(|path| {
            p.freezes(path) || p.in_corpus(path) || (verb != "truncate" && p.holds(path))
        })
    };
    // Written over: a frozen file, or a case that is there already (a new case is welcome).
    let overwrites = |name: &str| {
        paths(cwd, name, p).iter().any(|path| {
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
        // What PowerShell writes with (`Set-Content`, `Out-File`) comes here as `tee`.
        let what = match verb {
            "tee" => format!("writing {name}"),
            _ => format!("`{verb}` on {name}"),
        };
        format!(
            "{what}: it is frozen while a unit is pinned (the rules, the cases and the original do not change, and a case is never replaced; ask the person)"
        )
    })
}

/// The file that a program writes by an option of its own: `curl -o`, `wget -O`, `sort -o`.
fn output_verdict(words: &[String], cwd: &Path, p: &Protected) -> Option<String> {
    let program = base(words.first()?);
    let args = &words[1..];
    let hit = match program {
        "curl" | "wget" | "sort" => {
            let (letter, long) = match program {
                "curl" => ('o', "--output"),
                "wget" => ('O', "--output-document"),
                _ => ('o', "--output"),
            };
            // `curl -O` writes a file with the name that ends the address.
            let remote = program == "curl"
                && (args.iter().any(|w| w == "--remote-name")
                    || has_short(args, 'O', "AbcCdDeEFHKmoPQrtTuUwxXyYz", ""));
            let named = args
                .iter()
                .filter(|w| remote && w.contains('/'))
                .filter_map(|w| w.split(['?', '#']).next()?.rsplit('/').next())
                .find(|name| !name.is_empty() && writes_over(name, cwd, p));
            args.iter()
                .enumerate()
                .find_map(|(i, w)| {
                    let next = || args.get(i + 1).map(String::as_str);
                    let value = if let Some(rest) = w.strip_prefix(long) {
                        rest.strip_prefix('=').or_else(next)
                    } else if w.starts_with('-') && !w.starts_with("--") {
                        let (_, rest) = w.split_once(letter)?;
                        if rest.is_empty() { next() } else { Some(rest) }
                    } else {
                        None
                    };
                    value.filter(|name| writes_over(name, cwd, p))
                })
                .or(named)
        }
        "sponge" | "ed" | "ex" => operands(args)
            .into_iter()
            .find(|name| writes_over(name, cwd, p)),
        _ => None,
    };
    hit.map(|name| {
        format!("`{program}` writing {name}: it is frozen while a unit is pinned, and a case is never replaced (ask the person)")
    })
}

/// A frozen file, or a case that is there already.
fn writes_over(name: &str, cwd: &Path, p: &Protected) -> bool {
    paths(cwd, name, p)
        .iter()
        .any(|path| p.freezes(path) || (p.in_corpus(path) && path.is_file()))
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
    let mut hits = files.filter(|t| writes_over(t, cwd, p));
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
    if let Some(folder) = script::removes(&text, cwd, p) {
        return Some(format!(
            "this script deletes {folder}, which holds frozen files: name the files"
        ));
    }
    let name = p.names.iter().find(|n| text.contains(n.as_str()))?;
    script::writes(&text, cwd, p).then(|| {
        format!("this script names {name} and writes: it is frozen while a unit is pinned. Use the Edit tool if it is yours to change, or ask the person")
    })
}

/// The text a shell is told to run: `bash -c "…"`, `powershell -Command "…"`.
fn shell_text(words: &[String]) -> Option<String> {
    let shows = words.first().is_some_and(|w| is(w, SHOWERS));
    if let Some(text) = super::powershell::shell_text(words).filter(|_| !shows) {
        return Some(text);
    }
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
        .or_else(|| output_verdict(words, cwd, p))
        .or_else(|| find_verdict(words, cwd, p))
        .or_else(|| redirect_verdict(cmd, cwd, p))
        .or_else(|| script_verdict(cmd, cwd, p))
}

/// Words that a command may start with, before the program it runs.
const BEFORE_A_COMMAND: &[&str] = &[
    "{", "if", "then", "elif", "else", "while", "until", "do", "!", "time", "command", "builtin",
];
/// How many folders one command is judged in. Nobody moves that often without knowing where to.
const FOLDERS: usize = 16;

/// Add the folders of `more` that `to` does not have.
fn merge(to: &mut Vec<PathBuf>, more: &[PathBuf]) {
    for dir in more {
        if to.len() < FOLDERS && !to.contains(dir) {
            to.push(dir.clone());
        }
    }
}

/// The folders the shell may be in, read off the commands of one line. A `cd` moves it for sure
/// only outside a pipe, a block and the background, when nothing decides whether it runs. Where
/// that is not so, both the old folder and the new one are kept. A subshell ends where it began.
struct Folders {
    now: Vec<PathBuf>,
    /// Where it still is if a `cd` of this `&&` chain did not run or failed.
    maybe: Vec<PathBuf>,
    /// Where the list began, that `&` would run apart.
    list: Vec<PathBuf>,
    seen: Vec<PathBuf>,
    /// `now`, `maybe` and `list` from before each subshell that is open.
    outside: Vec<[Vec<PathBuf>; 3]>,
    /// A `case` was read: a `)` may close a branch and not a subshell.
    cased: bool,
    blocks: usize,
}

impl Folders {
    fn new(cwd: PathBuf) -> Self {
        Self {
            now: vec![cwd.clone()],
            maybe: Vec::new(),
            list: vec![cwd.clone()],
            seen: vec![cwd],
            outside: Vec::new(),
            cased: false,
            blocks: 0,
        }
    }

    /// What the operators before `cmd` do, and the block it opens or closes.
    fn enter(&mut self, cmd: &Cmd) {
        for operator in &cmd.before {
            match *operator {
                "(" => self
                    .outside
                    .push([self.now.clone(), self.maybe.clone(), self.list.clone()]),
                ")" => {
                    if let Some([now, maybe, list]) = self.outside.pop() {
                        if self.cased {
                            merge(&mut self.now, &now);
                        } else {
                            (self.now, self.maybe, self.list) = (now, maybe, list);
                        }
                    }
                }
                ";" | "||" | "&" => {
                    merge(&mut self.now, &std::mem::take(&mut self.maybe));
                    if *operator == "&" {
                        merge(&mut self.now, &self.list);
                    }
                    // Inside a block the list is still the one the block is part of.
                    if *operator != "||" && self.blocks == 0 {
                        self.list = self.now.clone();
                    }
                }
                _ => {}
            }
        }
        // Also after `do`, `then` or `{`: up to the first word that is not one of those.
        let keywords = skipped(cmd) + 1;
        for word in cmd.words.iter().take(keywords) {
            match word.as_str() {
                "{" | "if" | "while" | "until" | "for" | "select" => self.blocks += 1,
                "case" => {
                    self.cased = true;
                    self.blocks += 1;
                }
                "}" | "fi" | "done" | "esac" => self.blocks = self.blocks.saturating_sub(1),
                _ => {}
            }
        }
    }

    /// Where `cmd` leaves the shell. `after` are the operators that follow it.
    fn leave(&mut self, cmd: &Cmd, after: &[&str]) {
        let skipped = skipped(cmd);
        let (verb, rest) = match &cmd.words[skipped..] {
            [verb, rest @ ..] => (verb.as_str(), rest),
            [] => return,
        };
        let to = rest.first();
        // What `eval` runs moves this shell: it may be in either folder.
        if verb == "eval" {
            for inner in parse(&rest.join(" ")) {
                if let [verb, to, ..] = inner.words.as_slice()
                    && matches!(verb.as_str(), "cd" | "pushd")
                {
                    let moved: Vec<PathBuf> = self.now.iter().map(|d| resolve(d, to)).collect();
                    merge(&mut self.seen, &moved);
                    merge(&mut self.now, &moved);
                }
            }
            return;
        }
        // Back to a folder it was in before: any of them.
        if verb == "popd" || (verb == "cd" && to.is_some_and(|to| to == "-")) {
            merge(&mut self.now, &self.seen);
            return;
        }
        let Some(to) = to.filter(|to| !to.starts_with(['-', '$'])) else {
            return;
        };
        if !matches!(verb, "cd" | "pushd") {
            return;
        }
        let moved: Vec<PathBuf> = self.now.iter().map(|dir| resolve(dir, to)).collect();
        merge(&mut self.seen, &moved);
        // After a `case`, which `)` ends a subshell is not known.
        let apart = self.cased
            || self.blocks > 0
            || skipped > 0
            // `)` right before a command is the branch of a `case`.
            || cmd.before.last() == Some(&")")
            || cmd.before.iter().any(|o| matches!(*o, "|" | "||"))
            || matches!(after.first(), Some(&("|" | "&")));
        if apart {
            merge(&mut self.now, &moved);
            return;
        }
        if cmd.before.contains(&"&&") || !moved.iter().all(|dir| dir.is_dir()) {
            merge(&mut self.maybe, &self.now);
        }
        self.now = moved;
    }
}

/// The words of `cmd` before the one that names what it does.
fn skipped(cmd: &Cmd) -> usize {
    cmd.words
        .iter()
        .take_while(|w| BEFORE_A_COMMAND.contains(&w.as_str()))
        .count()
}

/// Every simple command of `command`, also those a shell, `eval` or `$(…)` runs, with each folder
/// it may run in, and then as `plain.rs` reads the line. The first that `judge` refuses.
fn walk(
    command: &str,
    cwd: PathBuf,
    judge: &dyn Fn(&Cmd, &Path) -> Option<String>,
) -> Option<String> {
    followed_walk(command, cwd.clone(), 0, judge)
        .or_else(|| plain::walk(command, cwd, 0, judge, &shell_text))
}

/// The commands with the folders that subshells, pipes and blocks leave them in.
fn followed_walk(
    command: &str,
    cwd: PathBuf,
    depth: usize,
    judge: &dyn Fn(&Cmd, &Path) -> Option<String>,
) -> Option<String> {
    if depth > 4 {
        return None;
    }
    let cmds = parse(command);
    let mut folders = Folders::new(cwd);
    for (at, cmd) in cmds.iter().enumerate() {
        folders.enter(cmd);
        for cwd in &folders.now {
            if let Some(why) = judge(cmd, cwd) {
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
                .find_map(|t| followed_walk(&t, cwd.clone(), depth + 1, judge));
            if nested.is_some() {
                return nested;
            }
        }
        let after = cmds.get(at + 1).map_or(&[][..], |next| &next.before);
        folders.leave(cmd, after);
    }
    None
}

/// Whether every `cd` of `command` says where it goes: not to somewhere only the shell knows.
fn followed(commands: &[Cmd]) -> bool {
    let unknown = |cmd: &Cmd| match cmd.words.as_slice() {
        [first, rest @ ..] if matches!(first.as_str(), "cd" | "pushd" | "popd") => rest
            .first()
            .is_none_or(|to| to.starts_with(['-', '$']) || to.contains(['*', '?'])),
        _ => false,
    };
    !commands.iter().any(unknown)
}

/// What is refused: by the folders that are followed, or by the plain reading. That one gives a
/// repository of its own to a `git` elsewhere only where no `cd` can be lost, or where the line is
/// plain enough for the followed folders to be right.
pub fn verdict(command: &str, cwd: &Path, p: &Protected) -> Option<String> {
    let sure = followed(&parse(command));
    let flat = followed(&parse_flat(command))
        && (plain::in_one_shell(command) || (sure && plain::is_plain(command)));
    followed_walk(command, cwd.to_path_buf(), 0, &|cmd, cwd| {
        simple(cmd, cwd, sure, p)
    })
    .or_else(|| {
        let judge = |cmd: &Cmd, cwd: &Path| simple(cmd, cwd, flat, p);
        plain::walk(command, cwd.to_path_buf(), 0, &judge, &shell_text)
    })
}

/// The rule that the followed folders may only add to: every literal `cd` in the order it is
/// written, and no `git` elsewhere where a `cd` can be lost.
#[cfg(all(test, unix))]
pub(super) fn read_in_order(command: &str, cwd: &Path, p: &Protected) -> Option<String> {
    let sure = followed(&parse_flat(command)) && plain::in_one_shell(command);
    let judge = |cmd: &Cmd, cwd: &Path| simple(cmd, cwd, sure, p);
    plain::walk(command, cwd.to_path_buf(), 0, &judge, &shell_text)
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
    walk(command, cwd.to_path_buf(), &|cmd, cwd| {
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
    walk(command, cwd.to_path_buf(), &|cmd, cwd| {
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
