//! The plain reading of a command line: braces are no more than characters, and every literal `cd`
//! moves what follows, in the order it is written. `shell.rs` follows subshells, pipes and blocks,
//! and what it misreads there could allow a command. So every line is read this way too, and what
//! this reading refuses stays refused, except on a line plain enough to have one reading only.

use super::guarded::resolve;
use super::words::{Cmd, parse_flat};
use std::path::{Path, PathBuf};

/// `walk` of the commands, also those a shell, `eval` or `$(…)` runs, each in the folder the last
/// literal `cd` before it names.
pub(super) fn walk(
    command: &str,
    mut cwd: PathBuf,
    depth: usize,
    judge: &dyn Fn(&Cmd, &Path) -> Option<String>,
    shell_text: &dyn Fn(&[String]) -> Option<String>,
) -> Option<String> {
    if depth > 4 {
        return None;
    }
    for cmd in parse_flat(command) {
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
            .find_map(|t| walk(&t, cwd.clone(), depth + 1, judge, shell_text));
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

/// Whether anything in the line may move to another folder.
fn changes_folder(command: &str) -> bool {
    let bare = command.replace(['\'', '"', '\\'], "");
    ["cd", "pushd", "popd"].iter().any(|w| bare.contains(w))
}

/// No subshell, pipe or substitution, where a `cd` does not last. One that is only text between
/// quotes is none, unless the text moves too: it may be a script for `sh -c`.
pub(super) fn in_one_shell(command: &str) -> bool {
    if !changes_folder(command) {
        return true;
    }
    let special = ['(', '|', '`'];
    let mut chars = command.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => {
                chars.next();
            }
            '\'' | '"' => {
                let mut text = String::new();
                while let Some(d) = chars.next().filter(|d| *d != c) {
                    text.push(d);
                    if d == '\\' && c == '"' {
                        text.extend(chars.next());
                    }
                }
                let runs = c == '"' && (text.contains("$(") || text.contains('`'));
                if runs || changes_folder(&text) && text.contains(special) {
                    return false;
                }
            }
            c if special.contains(&c) => return false,
            _ => {}
        }
    }
    true
}

/// Words after which the shell may be somewhere, or run something, that the text does not show.
const UNSEEN: &[&str] = &["case", "eval", "function", "trap", "coproc", "alias"];

/// Whether the parentheses of the line pair in one way only, and every command in it is where it
/// is seen: no escape, comment, heredoc, backtick, `${…}`, `case` or function, no `$(…)` but of
/// plain words, and quotes that run nothing. A quoted text that moves has to be as plain itself.
pub(super) fn is_plain(command: &str) -> bool {
    let name = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut chars = command.chars().peekable();
    let mut open = 0usize;
    let mut word = String::new();
    // The `(` just read, with only spaces after it.
    let mut opened = false;
    while let Some(c) = chars.next() {
        if name(c) || c == '-' || c == '.' || c == '/' {
            word.push(c);
            opened = false;
            continue;
        }
        if UNSEEN.contains(&word.as_str()) {
            return false;
        }
        word.clear();
        match c {
            '\\' | '`' | '#' | '<' => return false,
            '\'' | '"' => {
                let mut text = String::new();
                loop {
                    match chars.next() {
                        None => return false,
                        Some(d) if d == c => break,
                        Some('\\') if c == '"' => return false,
                        Some(d) => text.push(d),
                    }
                }
                let runs =
                    c == '"' && (text.contains("$(") || text.contains("${") || text.contains('`'));
                if runs || changes_folder(&text) && !is_plain(&text) {
                    return false;
                }
            }
            '$' => match chars.peek() {
                Some('(') => {
                    chars.next();
                    let mut plain = false;
                    for d in chars.by_ref() {
                        if d == ')' {
                            plain = true;
                            break;
                        }
                        if !(name(d) || " .-/".contains(d)) {
                            return false;
                        }
                    }
                    if !plain {
                        return false;
                    }
                }
                Some('{' | '\'' | '"') => return false,
                // `$#`, `$?`, `$$`: the character after it is no syntax.
                Some(&d) if "#?$!@*".contains(d) => {
                    chars.next();
                }
                _ => {}
            },
            '(' => open += 1,
            // `f()` defines a function.
            ')' if opened => return false,
            ')' => match open.checked_sub(1) {
                Some(left) => open = left,
                None => return false,
            },
            _ => {}
        }
        opened = c == '(' || (opened && c.is_whitespace());
    }
    open == 0 && !UNSEEN.contains(&word.as_str())
}
