//! A `[diff.fuzz] args` list for the options that nothing runs.

use super::parse::Opt;
use regex::Regex;
use std::sync::OnceLock;

/// Words in a description that mean the option changes something outside the output.
const TEXT_WORDS: [&str; 19] = [
    "write",
    "writes",
    "delete",
    "deletes",
    "remove",
    "removes",
    "overwrite",
    "overwrites",
    "rewrite",
    "in-place",
    "inplace",
    "modify",
    "truncate",
    "unlink",
    "erase",
    "kill",
    "wipe",
    "purge",
    "rename",
];

/// Words in a name (`--output`, `--in-place`, `-w`) that mean the same.
const NAME_WORDS: [&str; 17] = [
    "output",
    "out",
    "write",
    "delete",
    "remove",
    "rm",
    "force",
    "overwrite",
    "in-place",
    "inplace",
    "truncate",
    "install",
    "move",
    "rename",
    "update",
    "clean",
    "fix",
];

/// Options that only print help or the version: their text differs on purpose.
pub const INFORMATION: [&str; 6] = ["--help", "-h", "-?", "--usage", "--version", "-V"];

/// Only prints help or the version. `-h` and `-V` alone mean that, but `sort -h` is
/// `--human-numeric-sort` and `sort -V` is `--version-sort`: a long name of another meaning decides.
pub fn is_information(opt: &Opt) -> bool {
    let known = |n: &String| INFORMATION.contains(&n.as_str());
    opt.names.iter().all(known)
        || opt
            .names
            .iter()
            .any(|n| ["--help", "--usage", "--version"].contains(&n.as_str()))
}

/// The option may write or delete files: running it on the corpus could damage it.
pub fn may_write(opt: &Opt) -> bool {
    let named = opt
        .names
        .iter()
        .any(|n| NAME_WORDS.contains(&n.trim_start_matches('-')));
    let words = |word: &str| TEXT_WORDS.contains(&word);
    named
        || opt
            .text
            .to_lowercase()
            .split(|c: char| !c.is_alphanumeric() && c != '-')
            .any(words)
}

fn number() -> &'static Regex {
    static RE: OnceLock<Regex> = OnceLock::new();
    RE.get_or_init(|| {
        Regex::new(
            "(?i)^(n|num|number|int|integer|float|count|lines|bytes|seconds|secs|depth|jobs|port|width|columns|cols|size|limit|max|min|duration|uint|u?int(8|16|32|64)|bits|level|len|length|levels|threads|ms|msec|millis|offset|total|rate|factor|ratio|timeout|delay|percent|pct|seed|nbits|nbytes)$",
        )
        .expect("a fixed pattern")
    })
}

/// What the option takes, as the words of a `[diff.fuzz] args` entry.
fn value(opt: &Opt) -> Option<String> {
    let hint = opt.value.as_deref()?;
    if opt.value_optional {
        return None;
    }
    let inner = hint.trim_matches(['<', '>', '[', ']', '{', '}']);
    let counted = opt
        .text
        .trim_start()
        .to_lowercase()
        .starts_with("number of");
    let choices: Vec<&str> = inner.split(['|', ',']).collect();
    let plain = |c: &&str| {
        !c.is_empty()
            && c.chars()
                .all(|c| c.is_ascii_alphanumeric() || "_.-".contains(c))
    };
    if choices.len() > 1 && choices.iter().all(plain) {
        return Some(choices[0].to_string());
    }
    Some(
        if counted || number().is_match(inner) {
            "{number}"
        } else {
            "{word}"
        }
        .to_string(),
    )
}

/// One entry: the long name when there is one, with a placeholder when it takes a value.
fn entry(opt: &Opt) -> String {
    let name = opt
        .names
        .iter()
        .find(|n| n.starts_with("--"))
        .or(opt.names.first())
        .map_or("", String::as_str);
    let mut words = vec![name.to_string()];
    words.extend(value(opt));
    let quoted: Vec<String> = words.iter().map(|w| format!("\"{w}\"")).collect();
    format!("[{}]", quoted.join(", "))
}

/// TOML for the `[diff.fuzz]` table, one option a line. The ones that may write say so.
pub fn args_list(untested: &[&Opt]) -> String {
    let mut out = String::from("[diff.fuzz]\nargs = [\n");
    let mut seen = std::collections::HashSet::new();
    for opt in untested {
        // `--check=quiet` and `--check=silent` are one entry here.
        if !seen.insert(entry(opt)) {
            continue;
        }
        let note = if may_write(opt) {
            "  # may write or delete files: check before keeping it"
        } else {
            ""
        };
        out.push_str(&format!("  {},{note}\n", entry(opt)));
    }
    out.push_str("]\n");
    out
}
