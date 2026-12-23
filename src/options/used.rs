//! Which options a contract runs: the arguments of its cases, of `[diff.fuzz] args`, and the
//! options in the commands themselves.

use crate::diff::DiffOptions;
use std::collections::BTreeSet;

/// The options that exist, so that `-n5` is read as `-n` and a value, and `-abc` as three.
#[derive(Debug, Default)]
pub struct Documented {
    pub names: BTreeSet<String>,
    /// The ones that take a value: what follows them in the same word is that value.
    pub takes_value: BTreeSet<String>,
}

/// The names that something runs, by where.
#[derive(Debug, Default)]
pub struct Used {
    /// Run by every `cargo riir diff`: the commands and the `[[diff.case]]` arguments.
    pub cases: BTreeSet<String>,
    /// Run only with `--fuzz`.
    pub fuzz: BTreeSet<String>,
}

impl Used {
    pub fn read(opts: &DiffOptions, documented: &Documented) -> Used {
        let mut used = Used::default();
        let mut words = vec![opts.old.as_str(), opts.new.as_str()];
        words.extend(opts.cases.iter().map(|c| c.args.as_str()));
        // A program that remembers is run in steps. `before` is not the program: its words are not options of it.
        words.extend(
            opts.cases
                .iter()
                .flat_map(|c| c.steps.iter().map(String::as_str)),
        );
        if let Some(help) = &opts.help {
            words.extend([help.old.as_str(), help.new.as_str()]);
        }
        for line in words {
            mark(&shell_words(line), documented, &mut used.cases);
        }
        for option in &opts.fuzz_args {
            mark(option, documented, &mut used.fuzz);
        }
        used
    }

    pub fn exercised(&self, names: &[String]) -> bool {
        names.iter().any(|n| self.cases.contains(n))
    }

    pub fn fuzzed(&self, names: &[String]) -> bool {
        names.iter().any(|n| self.fuzz.contains(n))
    }
}

/// Add the options that these words run. After `--` everything is a value.
fn mark(words: &[String], documented: &Documented, into: &mut BTreeSet<String>) {
    for word in words {
        if word == "--" {
            break;
        }
        if let Some(long) = word.strip_prefix("--") {
            let name = long.split('=').next().unwrap_or(long);
            if !name.is_empty() {
                into.insert(format!("--{name}"));
            }
        } else if word.len() > 1 && word.starts_with('-') {
            single_dash(word, documented, into);
        }
    }
}

/// `-cpuprofile` is one option in Go and `-abc` is three in GNU. When the first is documented, it
/// is the first. Letters after one that takes a value are that value (`-n5`).
fn single_dash(word: &str, documented: &Documented, into: &mut BTreeSet<String>) {
    let whole = word.split('=').next().unwrap_or(word);
    if documented.names.contains(whole) {
        into.insert(whole.to_string());
        return;
    }
    for letter in word[1..].chars() {
        let name = format!("-{letter}");
        let takes = documented.takes_value.contains(&name);
        into.insert(name);
        if takes {
            break;
        }
    }
}

/// Split a command line the way a shell does, as far as quotes and backslashes go.
pub fn shell_words(line: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut quote: Option<char> = None;
    let mut chars = line.chars();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '\'' | '"') => {
                quote = Some(c);
                word.get_or_insert_with(String::new);
            }
            (Some('\''), c) => word.get_or_insert_with(String::new).push(c),
            (_, '\\') => {
                if let Some(next) = chars.next() {
                    word.get_or_insert_with(String::new).push(next);
                }
            }
            (None, c) if c.is_whitespace() => words.extend(word.take()),
            (_, c) => word.get_or_insert_with(String::new).push(c),
        }
    }
    words.extend(word);
    words
}
