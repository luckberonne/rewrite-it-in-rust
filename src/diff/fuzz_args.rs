//! Arguments for generated cases: `[diff.fuzz] args = [["-l"], ["--max", "{number}"]]`.
//!
//! Mutating files never reaches the code that reads options. Each generated case gets a
//! combination of the options the user listed, in the order they listed them, and about one in
//! ten gets one of them wrong on purpose (an unknown option, a missing value, an odd value, an
//! option twice), because a port often differs only in how it complains.
//!
//! The values never go through the shell: they travel in `RIIR_ARG_n` variables, and the command
//! line only has `"$RIIR_ARG_n"` (`"%RIIR_ARG_n%"` on Windows), as `{}` does with the input path.
//! A value with spaces, quotes or `$` reaches the program as it is. The line that is shown and
//! saved quotes the values for a shell, so that it can be pasted into a `[[diff.case]]`.

use super::CaseSpec;
use crate::fuzz::{NUMBERS, Rng};
use anyhow::{Result, bail};
use std::fmt::Write;
use std::time::Instant;

mod pairs;
mod words;

pub(in crate::diff) use pairs::Pairs;

/// Variables holding the values: `RIIR_ARG_0`, `RIIR_ARG_1`…
const NAME: &str = "RIIR_ARG_";

/// One case in this many has something wrong in its arguments.
const INVALID_ONE_IN: usize = 10;

/// What `{number}` becomes when the arguments are meant to be valid.
const VALID_NUMBERS: [&str; 9] = ["0", "1", "2", "3", "7", "10", "42", "100", "1000"];

/// What `{word}` becomes. Nothing here has a quote, a `%`, a newline or an empty string: no shell
/// can pass those the same way on every system.
const WORDS: [&str; 9] = [
    "a",
    "word",
    "two words",
    "é",
    "日本語",
    "$HOME",
    "*",
    "it's",
    "a;b",
];

/// What `{word}` becomes in an argument that is odd on purpose.
const ODD_WORDS: [&str; 7] = ["--", "-", "--help", "-0", "\t", " ", "🦀🦀"];

const UNKNOWN: [&str; 3] = ["--no-such-option", "-Q", "--="];

/// Placeholders a value can be.
const PLACEHOLDERS: [&str; 3] = ["{number}", "{word}", "{input_word}"];

/// What `{input_word}` is, and the words of the input it can take.
const INPUT_WORD: &str = "{input_word}";

/// Reject what could not reach the programs as it is written.
pub fn check_options(options: &[Vec<String>]) -> Result<()> {
    for (n, option) in options.iter().enumerate() {
        let at = format!("[diff.fuzz] args, option {}", n + 1);
        if option.is_empty() {
            bail!(
                "{at}: an option is a list such as [\"--max\", \"{{number}}\"], not an empty one"
            );
        }
        for token in option {
            if token.is_empty() {
                bail!("{at}: an empty value can't be passed the same way on every system");
            }
            if token.contains(['"', '\0', '\n', '\r']) || token.ends_with('\\') {
                bail!(
                    "{at}: `{}` has a double quote, a line break or a final backslash, which cmd and sh read differently",
                    token.escape_debug()
                );
            }
            let looks_like_one = token.len() > 2
                && token.starts_with('{')
                && token.ends_with('}')
                && token[1..token.len() - 1]
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c == '_');
            if looks_like_one && !PLACEHOLDERS.contains(&token.as_str()) && token != "{out}" {
                bail!(
                    "{at}: unknown placeholder {token}; there are {{number}}, {{word}} and {{input_word}}"
                );
            }
        }
    }
    Ok(())
}

/// The arguments of one generated case: groups of values, each one of the listed options.
#[derive(Debug, Clone)]
pub(super) struct ArgSet {
    /// What the case already had.
    base_args: String,
    base_env: Vec<(String, String)>,
    groups: Vec<Vec<String>>,
    /// What is wrong with them on purpose, if anything.
    pub(super) invalid: Option<&'static str>,
    /// `{input_word}` was asked for and the input had no word: `{word}` took its place.
    pub(super) no_word: bool,
}

/// What a value can be filled from besides the random generator.
struct Fill<'a> {
    /// The words of the case's input.
    words: &'a [String],
    no_word: bool,
}

fn value(token: &str, odd: bool, rng: &mut Rng, fill: &mut Fill) -> String {
    let token = if token == INPUT_WORD && (odd || fill.words.is_empty()) {
        fill.no_word |= !odd;
        "{word}"
    } else {
        token
    };
    match (token, odd) {
        (INPUT_WORD, _) => words::pick(fill.words, rng),
        ("{number}", false) => (*rng.pick(&VALID_NUMBERS)).to_string(),
        ("{number}", true) => (*rng.pick(&NUMBERS)).to_string(),
        ("{word}", false) => (*rng.pick(&WORDS)).to_string(),
        ("{word}", true) => (*rng.pick(&ODD_WORDS)).to_string(),
        _ => token.to_string(),
    }
}

/// The words `{input_word}` can take from an input, when some option has the placeholder.
pub(super) fn input_words(options: &[Vec<String>], data: &[u8]) -> Vec<String> {
    let used = options.iter().flatten().any(|t| t == INPUT_WORD);
    if used { words::words(data) } else { Vec::new() }
}

/// Choose arguments for one case from `options`: each option is in with probability a half, and
/// `pairs` steps in when too few cases are left to run every pair of options together.
pub(super) fn pick(
    options: &[Vec<String>],
    base: (&str, &[(String, String)]),
    words: &[String],
    pairs: &mut Pairs,
    rng: &mut Rng,
) -> ArgSet {
    let wrong = rng.below(INVALID_ONE_IN) == 0;
    let mut chosen: Vec<usize> = (0..options.len()).filter(|_| rng.below(2) == 0).collect();
    if wrong && chosen.is_empty() && !options.is_empty() {
        chosen.push(rng.below(options.len()));
    }
    let chosen = pairs.choose(chosen, wrong);
    let mut fill = Fill {
        words,
        no_word: false,
    };
    let mut groups: Vec<Vec<String>> = chosen
        .iter()
        .map(|&i| {
            options[i]
                .iter()
                .map(|t| value(t, false, rng, &mut fill))
                .collect()
        })
        .collect();
    let invalid = wrong.then(|| spoil(options, &chosen, &mut groups, &mut fill, rng));
    ArgSet {
        base_args: base.0.to_string(),
        base_env: base.1.to_vec(),
        groups,
        invalid,
        no_word: fill.no_word,
    }
}

/// Make the arguments wrong in one way, and say which.
fn spoil(
    options: &[Vec<String>],
    chosen: &[usize],
    groups: &mut Vec<Vec<String>>,
    fill: &mut Fill,
    rng: &mut Rng,
) -> &'static str {
    let unknown = |groups: &mut Vec<Vec<String>>, rng: &mut Rng| {
        let at = rng.below(groups.len() + 1);
        groups.insert(at, vec![(*rng.pick(&UNKNOWN)).to_string()]);
        "unknown option"
    };
    match rng.below(4) {
        0 => unknown(groups, rng),
        1 => {
            let with_value: Vec<usize> =
                (0..groups.len()).filter(|&k| groups[k].len() > 1).collect();
            if with_value.is_empty() {
                return unknown(groups, rng);
            }
            groups[*rng.pick(&with_value)].pop();
            "missing value"
        }
        2 => {
            let slots: Vec<(usize, usize)> = (0..groups.len())
                .flat_map(|k| (0..groups[k].len()).map(move |t| (k, t)))
                .filter(|&(k, t)| PLACEHOLDERS.contains(&options[chosen[k]][t].as_str()))
                .collect();
            if slots.is_empty() {
                return unknown(groups, rng);
            }
            let (k, t) = *rng.pick(&slots);
            groups[k][t] = value(&options[chosen[k]][t], true, rng, fill);
            "odd value"
        }
        _ => {
            if groups.is_empty() {
                return unknown(groups, rng);
            }
            let k = rng.below(groups.len());
            // With other values, if it takes any: the same twice shows nothing.
            let again = options[chosen[k]]
                .iter()
                .map(|t| value(t, false, rng, fill))
                .collect();
            groups.insert(k + 1, again);
            "repeated option"
        }
    }
}

impl ArgSet {
    /// How many groups there are to keep or drop.
    pub(super) fn len(&self) -> usize {
        self.groups.len()
    }

    /// All of them: the case as it was generated.
    pub(super) fn all(&self) -> Vec<bool> {
        vec![true; self.groups.len()]
    }

    fn values<'a>(&'a self, keep: &'a [bool]) -> impl Iterator<Item = &'a String> {
        self.groups
            .iter()
            .zip(keep)
            .filter(|(_, keep)| **keep)
            .flat_map(|(group, _)| group)
    }

    /// Give `case` the kept groups after the arguments and variables it already had.
    pub(super) fn apply(&self, case: &mut CaseSpec, keep: &[bool]) {
        case.args.clone_from(&self.base_args);
        case.env.clone_from(&self.base_env);
        for (n, token) in self.values(keep).enumerate() {
            if !case.args.is_empty() {
                case.args.push(' ');
            }
            case.args.push_str(&reference(n));
            case.env.push((format!("{NAME}{n}"), token.clone()));
        }
    }

    /// The same arguments as a shell reads them, to paste into a contract.
    pub(super) fn line(&self, keep: &[bool]) -> String {
        let mut line = self.base_args.clone();
        for token in self.values(keep) {
            if !line.is_empty() {
                line.push(' ');
            }
            line.push_str(&quote(token));
        }
        line
    }

    /// The arguments and variables the case had before these.
    pub(super) fn base(&self) -> (&str, &[(String, String)]) {
        (&self.base_args, &self.base_env)
    }
}

/// The fewest groups that still make `fails` true, by dropping them one at a time. `keep` tells
/// which stay. Tries `runs` candidates at most, and none after `deadline`; whatever it found
/// until then is still a smaller case. Returns what is kept and how many candidates it tried.
pub(super) fn fewest(
    len: usize,
    runs: usize,
    deadline: Option<Instant>,
    fails: &mut dyn FnMut(&[bool]) -> bool,
) -> (Vec<bool>, usize) {
    let mut keep = vec![true; len];
    let mut tried = 0;
    let room = |tried: usize| tried < runs && deadline.is_none_or(|d| Instant::now() < d);
    if len == 0 || !room(tried) {
        return (keep, tried);
    }
    // Often it is the input alone.
    let none = vec![false; len];
    tried += 1;
    if fails(&none) {
        return (none, tried);
    }
    loop {
        let mut dropped = false;
        for at in 0..len {
            // The last one standing was tried alone as the empty set.
            if !keep[at] || keep.iter().filter(|k| **k).count() == 1 || !room(tried) {
                continue;
            }
            let mut without = keep.clone();
            without[at] = false;
            tried += 1;
            if fails(&without) {
                keep = without;
                dropped = true;
            }
        }
        if !dropped {
            return (keep, tried);
        }
    }
}

#[cfg(not(windows))]
fn reference(n: usize) -> String {
    format!("\"${NAME}{n}\"")
}

#[cfg(windows)]
fn reference(n: usize) -> String {
    format!("\"%{NAME}{n}%\"")
}

/// A value as the shell of this system reads it. Plain words stay as they are.
fn quote(token: &str) -> String {
    let plain = token
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "_-+=:,./@".contains(c));
    match (plain, cfg!(windows)) {
        (true, _) => token.to_string(),
        (false, true) => format!("\"{token}\""),
        (false, false) => format!("'{}'", token.replace('\'', "'\\''")),
    }
}

/// A TOML basic string.
fn toml_string(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            c if c.is_control() => {
                let _ = write!(out, "\\u{:04X}", u32::from(c));
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// The `[[diff.case]]` that runs a saved input with the arguments it failed with.
pub(super) fn case_toml(
    spec: &CaseSpec,
    name: &str,
    path: &str,
    args: &str,
    env: &[(String, String)],
) -> String {
    let mut out = String::from("[[diff.case]]\n");
    let _ = writeln!(out, "name = {}", toml_string(name));
    let own_stdin = spec.stdin.as_ref().map(|p| p.display().to_string());
    if spec.input.is_some() {
        let _ = writeln!(out, "input = {}", toml_string(path));
        if let Some(stdin) = own_stdin {
            let _ = writeln!(out, "stdin = {}", toml_string(&stdin));
        }
    } else {
        let _ = writeln!(out, "stdin = {}", toml_string(path));
    }
    if !args.is_empty() {
        let _ = writeln!(out, "args = {}", toml_string(args));
    }
    if let Some(t) = spec.timeout {
        let _ = writeln!(out, "timeout = {}", t.as_secs_f64());
    }
    if !env.is_empty() {
        out.push_str("env = { ");
        let pairs: Vec<String> = env
            .iter()
            .map(|(k, v)| format!("{} = {}", toml_string(k), toml_string(v)))
            .collect();
        out.push_str(&pairs.join(", "));
        out.push_str(" }\n");
    }
    if !spec.unset.is_empty() {
        let names: Vec<String> = spec.unset.iter().map(|n| toml_string(n)).collect();
        let _ = writeln!(out, "unset = [{}]", names.join(", "));
    }
    if let Some(fixture) = &spec.fixture {
        let shown = fixture.display().to_string().replace('\\', "/");
        let _ = writeln!(out, "fixture = {}", toml_string(&shown));
    }
    if let Some(before) = &spec.before {
        let _ = writeln!(out, "before = {}", toml_string(before));
    }
    out
}

#[cfg(test)]
mod tests;
