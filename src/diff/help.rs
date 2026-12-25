//! Running a program with its help option, for `cargo riir options`.
//!
//! It goes through the same shell, environment and time limit as a case, so that a `clean_env`
//! contract gets the help text it will get in a diff.

use super::exec::run_one;
use super::files::{OUT, Place};
use super::fresh;
use super::time::Limits;
use super::{CaseSpec, DiffOptions};
use anyhow::{Context, Result, bail};

/// The option each program is asked for its help with: `[diff] help`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Help {
    pub old: String,
    pub new: String,
}

/// Which program.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Old,
    New,
}

/// The program could not be started: there may be none yet.
#[derive(Debug)]
pub struct NotThere(String);

impl std::fmt::Display for NotThere {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NotThere {}

/// The words of a shell line, as they are written: quotes hold one together.
fn words(line: &str) -> Vec<(usize, &str)> {
    let mut out = Vec::new();
    let (mut start, mut quote) = (None, None);
    for (i, c) in line.char_indices() {
        match quote {
            Some(q) if c == q => quote = None,
            Some(_) => {}
            None if c.is_whitespace() => {
                out.extend(start.take().map(|from| (from, &line[from..i])));
                continue;
            }
            None if c == '\'' || c == '"' => quote = Some(c),
            None => {}
        }
        start.get_or_insert(i);
    }
    out.extend(start.map(|from| (from, &line[from..])));
    out
}

/// The command without the places for its outputs, where it is asked for help: it writes none, and
/// reads such a path as an argument of its own. Only in the command that the help flag goes to, and
/// not where the word is needed: the program, what an option or `cd` takes, a redirection.
fn without_outputs(template: &str) -> String {
    let words = words(template);
    let ends = |w: &str| w.ends_with(';') || matches!(w, "&&" | "||" | "|" | "&");
    let from = words
        .iter()
        .rposition(|(_, w)| ends(w))
        .map_or(0, |i| i + 1);
    let mut line = template.to_string();
    // From the end, so that the places before stay where they are.
    for i in (from + 1..words.len()).rev() {
        let (at, word) = words[i];
        let before = words[i - 1].1;
        let needed = word.contains(['\'', '"', '<', '>'])
            || before.ends_with(['<', '>'])
            || (before.starts_with('-') && !before.contains('='))
            || matches!(before, "cd" | "pushd" | "mkdir");
        if word.contains(OUT) && !needed {
            let start = line[..at].trim_end().len();
            line.replace_range(start..at + word.len(), "");
        }
    }
    line
}

/// Programs that delete what they are pointed at, and everything when pointed at nothing.
const DESTROYS: &[&str] = &["find", "rm"];

/// Run another program that is named after them.
const WRAPPERS: &[&str] = &["command", "env", "exec", "nice", "nohup", "sudo", "xargs"];

/// The program that the help flag would reach, if it is one that deletes.
fn destroys(template: &str) -> Option<&'static str> {
    let mut segment = String::new();
    let mut quote = None;
    let mut last = '\0';
    let mut chars = template.chars();
    while let Some(c) = chars.next() {
        let separates = match quote {
            Some(q) => {
                if c == q {
                    quote = None;
                }
                false
            }
            None if c == '\'' || c == '"' => {
                quote = Some(c);
                false
            }
            None if c == '\\' => {
                segment.extend([c].into_iter().chain(chars.next()));
                continue;
            }
            // `2>&1` is a redirection.
            None => matches!(c, ';' | '|' | '(' | ')' | '\n') || (c == '&' && last != '>'),
        };
        last = c;
        if separates {
            segment.clear();
        } else {
            segment.push(c);
        }
    }
    let program = crate::options::shell_words(&segment)
        .into_iter()
        .find(|w| !w.contains('=') && !w.starts_with('-') && !WRAPPERS.contains(&w.as_str()))?;
    let name = program.rsplit('/').next().unwrap_or(&program);
    DESTROYS.iter().find(|d| **d == name).copied()
}

/// What `side` prints for its help option: stdout, then stderr, because some programs (Go's
/// `flag`) print their usage on stderr. A help option that exits with an error still counts.
pub fn run_help(opts: &DiffOptions, side: Side) -> Result<String> {
    let Some(help) = &opts.help else {
        bail!("there is no `help` in [diff]: say how to ask the programs for their options");
    };
    let (template, flag) = match side {
        Side::Old => (&opts.old, &help.old),
        Side::New => (&opts.new, &help.new),
    };
    if template.is_empty() {
        match side {
            Side::Old => bail!("the original is only recorded: its help can't be run"),
            Side::New => bail!(NotThere("the contract has no `new` command".to_string())),
        }
    }
    if let Some(program) = destroys(template) {
        bail!(
            "the command runs `{program}`, and a help option or a missing argument can make it delete: not run (`{template}`)"
        );
    }
    let asked = without_outputs(template);
    let case = CaseSpec {
        name: "help".into(),
        args: flag.clone(),
        ..CaseSpec::default()
    };
    // A command that writes in `{out}` needs a directory to exist, even if help writes nothing. With
    // `cwd = "fresh"` it is also where the command starts, and `{root}` names the project.
    let scratch = (opts.fresh || template.contains(OUT))
        .then(|| std::env::temp_dir().join(format!("riir-help-{}-{:?}", std::process::id(), side)));
    if let Some(dir) = &scratch {
        std::fs::create_dir_all(dir).with_context(|| format!("cannot create {}", dir.display()))?;
    }
    let place = Place {
        out: scratch.clone(),
        collects: false,
        cwd: scratch.clone().filter(|_| opts.fresh),
        root: opts.fresh.then(|| fresh::root(opts)),
        ..Place::default()
    };
    let limit = Limits::new(&case, opts).original();
    let run = run_one(&asked, &case, limit, opts, &place);
    if let Some(dir) = &scratch {
        let _ = std::fs::remove_dir_all(dir);
    }
    if let Some(e) = &run.spawn_error {
        bail!(NotThere(format!("`{asked} {flag}` did not start: {e}")));
    }
    if let Some(limit) = run.timed_out {
        bail!("`{asked} {flag}` took more than {limit}");
    }
    // The shell says 126 or 127 when it can't start the program: that is no help text.
    if matches!(run.code, Some(126 | 127 | 9009)) {
        let said = String::from_utf8_lossy(&run.stderr);
        let said = said.trim();
        bail!(NotThere(format!(
            "the help command failed: `{asked} {flag}` exited with {}{}",
            run.code.unwrap_or_default(),
            if said.is_empty() {
                String::new()
            } else {
                format!(": {said}")
            }
        )));
    }
    let mut text = String::from_utf8_lossy(&run.stdout).into_owned();
    text.push('\n');
    text.push_str(&String::from_utf8_lossy(&run.stderr));
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_command_that_deletes_is_not_asked_for_help() {
        for line in [
            "find {out} -delete",
            "rm -rf {out}",
            "cd x;rm {out}",
            "true && /bin/rm {out} 2>&1",
            "A=1 env rm {}",
            "find . -exec cat {} \\;",
        ] {
            assert!(destroys(line).is_some(), "{line}");
        }
        for line in [
            "rm -rf {out}/x; tool {}",
            "tool find {}",
            "echo 'a; rm x'",
            "firm {}",
        ] {
            assert_eq!(destroys(line), None, "{line}");
        }
    }

    #[test]
    fn only_the_places_for_outputs_are_dropped() {
        for (line, asked) in [
            ("tool {} {out}", "tool {}"),
            ("tool {} {out}/a.json {out}/b --strict", "tool {} --strict"),
            ("tool --out={out} x", "tool x"),
            ("tool -o {out} x", "tool -o {out} x"),
            ("tool x > {out}/y", "tool x > {out}/y"),
            ("cd {out} && tool {out}", "cd {out} && tool"),
            ("cp a {out}; tool 'a  b' {out}", "cp a {out}; tool 'a  b'"),
            ("{out}/tool x", "{out}/tool x"),
        ] {
            assert_eq!(without_outputs(line), asked, "{line}");
        }
    }
}
