//! Options that a help text only shows in use: `usage: tool [-q] [--max N] FILE`, or an example.
//!
//! Many programs, scripts above all, have no list of options at all, and others leave one out of it.

use super::parse::{Opt, indent, starts_like_option};
use regex::Regex;
use std::collections::{BTreeMap, BTreeSet};
use std::sync::OnceLock;

/// What is said about them: nobody described them.
pub(super) const TEXT: &str = "only shown in the usage or in an example";

/// A name, and what follows when it is a value for sure: `=N`, `[=WHEN]`, `<file>` or `FILE`.
fn name() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(concat!(
            r"(?:^|[\s\[({|,`'\x22])(--?[A-Za-z][A-Za-z0-9_-]*)",
            r"(\[=[^\s\]]+\]|=[^\s\]|)`'\x22]+| <[^>]+>| [A-Z][A-Z0-9_]*\b)?"
        ))
        .expect("a fixed pattern")
    })
}

/// `[-abcXY1]`, with nothing after it.
fn cluster() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| Regex::new(r"\[-([^\s\[\]<>=|-]{2,})\]").expect("a fixed pattern"))
}

/// Is `[-abc]` three options? BSD programs write them in alphabetical order, each one once, and a
/// word such as `verbose` is not.
fn are_letters(text: &str) -> bool {
    let letters: Vec<char> = text.chars().filter(char::is_ascii_alphabetic).collect();
    let rises = |key: fn(&char) -> char| letters.windows(2).all(|w| key(&w[0]) <= key(&w[1]));
    let once: BTreeSet<&char> = letters.iter().collect();
    once.len() == letters.len() && (rises(|c| *c) || rises(char::to_ascii_lowercase))
}

/// What runs the program in an example, and is not its name.
const RUNNERS: [&str; 10] = [
    "python", "python3", "node", "perl", "ruby", "php", "java", "sh", "bash", "env",
];

/// Programs that examples use around the one they are about.
const HELPERS: [&str; 12] = [
    "git", "cat", "echo", "printf", "export", "curl", "sudo", "diff", "find", "grep", "ls", "less",
];

/// A line that shows the program in use.
struct Shown<'a> {
    text: &'a str,
    /// It is part of the usage, which is only about the program. An example can start others.
    usage: bool,
}

/// The lines that show the program in use: the ones of the usage, those under a heading that says
/// examples, and any that starts with a prompt.
fn shown<'a>(lines: &[&'a str]) -> Vec<Shown<'a>> {
    let mut out = Vec::new();
    // How far the heading of the block is indented, and whether it is the usage.
    let mut block: Option<(usize, bool)> = None;
    for (at, line) in lines.iter().enumerate() {
        let text = line.trim_start();
        if text.is_empty() {
            continue;
        }
        let lower = text.to_ascii_lowercase();
        let heading = ["usage", "example", "synopsis"].iter().any(|word| {
            lower.strip_prefix(word).is_some_and(|rest| {
                let rest = rest.trim_start_matches('s');
                rest.is_empty()
                    || rest.starts_with(':')
                    || (*word == "usage" && rest.starts_with(' '))
            })
        });
        if heading {
            let usage = !lower.starts_with("example");
            block = Some((indent(line), usage));
            // `Usage of tool:` and `usage: tool -q` are on the same line.
            let rest = text.split_once(':').map(|(_, rest)| rest);
            out.extend(rest.map(|text| Shown { text, usage }));
            if usage && rest.is_none_or(|rest| rest.trim().is_empty()) {
                let calls = flat(&lines[at + 1..], indent(line));
                out.extend(calls.into_iter().map(|text| Shown { text, usage }));
            }
        } else if let Some((_, usage)) = block.filter(|(at, _)| indent(line) > *at) {
            // The options themselves, and what they do, were read already.
            if !starts_like_option(text) {
                out.push(Shown { text, usage });
            }
        } else {
            block = None;
            if text.starts_with("$ ") {
                out.push(Shown { text, usage: false });
            }
        }
    }
    out
}

/// The calls of a usage that is not indented under its heading: `Usage:`, then commands as they
/// are typed. They go on up to the next heading. A line says nothing by where it is, so only the
/// commands of one program count: the one that more lines call than any other.
fn flat<'a>(lines: &[&'a str], at: usize) -> Vec<&'a str> {
    let block: Vec<&str> = lines
        .iter()
        .filter(|line| !line.trim().is_empty())
        .take_while(|line| indent(line) == at && !line.trim_end().ends_with(':'))
        .map(|line| line.trim())
        .filter(|line| !line.starts_with('#'))
        // What follows ` # ` is said about the command.
        .map(|line| line.split_once(" # ").map_or(line, |(command, _)| command))
        .collect();
    let calls = |line: &&'a str| -> Vec<(&'a str, &'a str)> {
        commands(line)
            .into_iter()
            .filter_map(|command| {
                let mut words = command.split_whitespace();
                let first = words.find(|w| *w != "$" && !RUNNERS.contains(&program(w)))?;
                Some((program(first), command.trim()))
            })
            .collect()
    };
    let mut count: BTreeMap<&str, usize> = BTreeMap::new();
    for line in &block {
        let mut called: BTreeSet<&str> = calls(line).into_iter().map(|(name, _)| name).collect();
        // With no call of the tool itself, nothing is read: these are what its examples use.
        called.retain(|name| !HELPERS.contains(name));
        for name in called {
            *count.entry(name).or_default() += 1;
        }
    }
    let most = count.values().copied().max().unwrap_or(0);
    let mut first = count.iter().filter(|(_, n)| **n == most);
    let (Some((&program, _)), None) = (first.next(), first.next()) else {
        return Vec::new();
    };
    if most < 2 {
        return Vec::new();
    }
    block
        .iter()
        .flat_map(calls)
        .filter_map(|(name, command)| (name == program).then_some(command))
        .collect()
}

/// The last part of a path, when it can be a program and not an address.
fn program(word: &str) -> &str {
    if word.contains("://") {
        return "";
    }
    word.rsplit(['/', '\\']).next().unwrap_or(word)
}

/// How the program is called, going by the usage: `conv` of `usage: ./conv [-q] FILE`.
fn called<'a>(shown: &[Shown<'a>]) -> BTreeSet<&'a str> {
    let is_name = |w: &&str| {
        w.starts_with(|c: char| c.is_ascii_alphanumeric() || c == '_' || c == '.' || c == '/')
            && w.chars().any(|c| c.is_ascii_lowercase())
    };
    let first = shown.iter().filter(|s| s.usage).find_map(|s| {
        let words = s.text.split_whitespace().take_while(is_name);
        let names: BTreeSet<&str> = words
            .take(3)
            .map(program)
            .filter(|w| !RUNNERS.contains(w) && !w.is_empty())
            .collect();
        (!names.is_empty()).then_some(names)
    });
    first.unwrap_or_default()
}

/// The commands of a line: what is between `|`, `;` and `&`, unless brackets or quotes are open.
fn commands(line: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let (mut start, mut depth, mut quote) = (0, 0usize, None);
    let mut before = ' ';
    for (i, c) in line.char_indices() {
        match (quote, c) {
            (Some(q), _) if q == c => quote = None,
            (Some(_), _) => {}
            // `don't` opens nothing.
            (None, '\'' | '"')
                if (before.is_whitespace() || before == '=') && line[i + 1..].contains(c) =>
            {
                quote = Some(c);
            }
            (None, '[' | '(' | '{') => depth += 1,
            (None, ']' | ')' | '}') => depth = depth.saturating_sub(1),
            (None, '|' | ';' | '&') if depth == 0 => {
                out.push(&line[start..i]);
                start = i + 1;
            }
            _ => {}
        }
        before = c;
    }
    out.push(&line[start..]);
    out
}

/// What a line gives to the program: `curl -sL x | conv -q` only gives it `-q`.
fn given<'a>(line: &Shown<'a>, names: &BTreeSet<&str>) -> Vec<&'a str> {
    let all = commands(line.text);
    let one = all.len() == 1;
    let mut ours = line.usage || names.is_empty() && one;
    let mut out = Vec::new();
    for (i, command) in all.into_iter().enumerate() {
        let text = command.trim_start();
        let mut words = text.split_whitespace();
        let named = words.find(|w| names.contains(program(w)));
        if let Some(word) = named {
            ours = true;
            let at = word.as_ptr() as usize - command.as_ptr() as usize + word.len();
            out.push(&command[at..]);
            continue;
        }
        // `tool -a | -b FILE` is a choice.
        ours &= i == 0 || text.starts_with(['-', '[', '{', '<', '(']);
        if ours {
            out.push(command);
        }
    }
    out
}

/// Add to `options` the ones that are only shown in use.
pub(super) fn add(lines: &[&str], options: &mut Vec<Opt>) {
    let listed: BTreeSet<String> = options.iter().flat_map(|o| o.names.clone()).collect();
    let mut known = listed.clone();
    let mut found = |name: String, value: Option<String>, optional: bool| {
        if known.insert(name.clone()) {
            options.push(Opt {
                names: vec![name],
                value,
                value_optional: optional,
                text: TEXT.to_string(),
            });
        }
    };
    let shown = shown(lines);
    let called = called(&shown);
    for line in shown.iter().flat_map(|line| given(line, &called)) {
        let mut rest = line.to_string();
        for group in cluster().captures_iter(line) {
            if are_letters(&group[1]) {
                for letter in group[1].chars().filter(char::is_ascii_alphanumeric) {
                    found(format!("-{letter}"), None, false);
                }
                rest = rest.replace(&group[0], " ");
            }
        }
        for option in name().captures_iter(&rest) {
            let hint = option.get(2).map(|m| m.as_str().trim_start());
            let optional = hint.is_some_and(|h| h.starts_with("[="));
            let value = hint.map(|h| h.trim_matches(['[', ']', '=']).to_string());
            let name = option[1].trim_end_matches('-').to_string();
            // `-xzf` in an example is three options that the list has.
            let combined = !name.starts_with("--")
                && name.len() > 2
                && name[1..].chars().all(|c| listed.contains(&format!("-{c}")));
            if !combined {
                found(name, value, optional);
            }
        }
    }
}
