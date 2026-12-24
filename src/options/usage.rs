//! Options that a help text only shows in use: `usage: tool [-q] [--max N] FILE`, or an example.
//!
//! Many programs, scripts above all, have no list of options at all, and others leave one out of it.

use super::parse::{Opt, indent, starts_like_option};
use regex::Regex;
use std::collections::BTreeSet;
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

/// The lines that show the program in use: the ones of the usage, those under a heading that says
/// examples, and any that starts with a prompt.
fn shown<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let mut out = Vec::new();
    // How far the heading of the block is indented.
    let mut block: Option<usize> = None;
    for line in lines {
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
            block = Some(indent(line));
            // `Usage of tool:` and `usage: tool -q` are on the same line.
            out.extend(text.split_once(':').map(|(_, rest)| rest));
        } else if block.is_some_and(|at| indent(line) > at) {
            // The options themselves, and what they do, were read already.
            if !starts_like_option(text) {
                out.push(text);
            }
        } else {
            block = None;
            if text.starts_with("$ ") {
                out.push(text);
            }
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
    for line in shown(lines) {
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
