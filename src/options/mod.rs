//! `cargo riir options`: the options each program documents, and which of them nothing tests.
//!
//! A port that parses a flag and ignores it is the worst kind of bug (`date -r` in uutils did that
//! and stopped automatic updates in Ubuntu 25.10), and a case list only covers the options that
//! somebody thought of. With `[diff] help = "--help"` in the contract, this runs both programs'
//! help, reads the options out of it and says which ones the port does not document, which ones
//! only the port does, and which ones no `[[diff.case]]` and no `[diff.fuzz] args` runs.
//!
//! It is a report. Help text has no standard, so what could not be read is counted and said, and
//! `--fail-on-untested-options` is the only way it fails a build.

mod parse;
mod suggest;
#[cfg(test)]
mod tests;
mod usage;
mod used;

use crate::contract;
use crate::diff::{self, DiffOptions};
use crate::ui::{bold, dim, yellow};
use anyhow::{Context, Result, bail};
pub use parse::{Opt, Parsed, parse};
use serde::Serialize;
use std::collections::BTreeSet;
use std::path::Path;
use std::process::ExitCode;
pub(crate) use used::shell_words;
use used::{Documented, Used};

/// The lines shown of what could not be read.
const SHOWN: usize = 5;

/// What one program documents.
#[derive(Debug, Serialize)]
pub struct Side {
    pub options: Vec<Opt>,
    /// Lines that start like an option and were not understood.
    pub unread: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct Report {
    pub old: Side,
    /// Empty when `port_read` is false.
    pub new: Side,
    /// The port could be asked for its help. Before it exists, only the original is read.
    pub port_read: bool,
    /// Names the original documents and the port does not.
    pub missing_in_port: Vec<String>,
    /// Names the port documents and the original does not.
    pub only_in_port: Vec<String>,
    /// Options of the original that no case and no fuzz entry runs.
    pub untested: Vec<Opt>,
    /// Options of the original that only `--fuzz` runs.
    pub only_fuzzed: Vec<Opt>,
    /// Help and version options, left out of `untested`: each program may word them its own way.
    pub information_skipped: Vec<String>,
    /// A `[diff.fuzz]` table for `untested`.
    pub suggestion: Option<String>,
    /// What could not be judged, in words.
    pub notes: Vec<String>,
}

impl Side {
    fn names(&self) -> BTreeSet<&str> {
        self.options
            .iter()
            .flat_map(|o| o.names.iter().map(String::as_str))
            .collect()
    }
}

/// Compare the help of both programs with what the contract runs.
pub fn analyze(old_help: &str, new_help: Option<&str>, opts: &DiffOptions) -> Report {
    let port_read = new_help.is_some();
    let new_help = new_help.unwrap_or_default();
    let (old, new) = (parse(old_help), parse(new_help));
    let mut notes = Vec::new();
    for (who, side, text) in [("original", &old, old_help), ("port", &new, new_help)] {
        if side.options.is_empty() && (port_read || who == "original") {
            let what = if text.trim().is_empty() {
                "printed nothing"
            } else {
                "has no line that starts like an option"
            };
            notes.push(format!(
                "no option found: the help of the {who} {what}, so nothing can be compared for it"
            ));
        }
    }
    let (old, new) = (
        Side {
            options: old.options,
            unread: old.unread,
        },
        Side {
            options: new.options,
            unread: new.unread,
        },
    );
    let both = !old.options.is_empty() && !new.options.is_empty();
    let diff_of = |a: &Side, b: &Side| -> Vec<String> {
        let other = b.names();
        a.names()
            .into_iter()
            .filter(|n| !other.contains(n))
            .map(str::to_string)
            .collect()
    };
    let (missing_in_port, only_in_port) = if both {
        (diff_of(&old, &new), diff_of(&new, &old))
    } else {
        (Vec::new(), Vec::new())
    };
    let documented = documented(&old, &new);
    let used = Used::read(opts, &documented);
    let (mut untested, mut only_fuzzed, mut information_skipped) =
        (Vec::new(), Vec::new(), Vec::new());
    for opt in &old.options {
        if suggest::is_information(opt) {
            information_skipped.extend(opt.names.iter().cloned());
        } else if used.exercised(&opt.names) {
        } else if used.fuzzed(&opt.names) {
            only_fuzzed.push(opt.clone());
        } else {
            untested.push(opt.clone());
        }
    }
    let list: Vec<&Opt> = untested.iter().collect();
    let suggestion = (!untested.is_empty()).then(|| suggest::args_list(&list));
    Report {
        old,
        new,
        port_read,
        missing_in_port,
        only_in_port,
        untested,
        only_fuzzed,
        information_skipped,
        suggestion,
        notes,
    }
}

/// How many options the original documents, and how many of those a run of this contract runs
/// (with `--fuzz`, the ones it runs count too). `None` when the help can't be run or read: then
/// nothing is known, and nothing is said.
pub fn tally(opts: &DiffOptions) -> Option<(usize, usize)> {
    let help = diff::run_help(opts, diff::Side::Old).ok()?;
    let report = analyze(&help, Some(&help), opts);
    if report.nothing_found() {
        return None;
    }
    let documented = report
        .old
        .options
        .iter()
        .filter(|o| !suggest::is_information(o))
        .count();
    let left = report.untested.len()
        + if opts.fuzz > 0 {
            0
        } else {
            report.only_fuzzed.len()
        };
    Some((documented.saturating_sub(left), documented))
}

/// Every name either program documents, and which take a value.
fn documented(old: &Side, new: &Side) -> Documented {
    let mut found = Documented::default();
    for opt in old.options.iter().chain(&new.options) {
        found.names.extend(opt.names.iter().cloned());
        if opt.value.is_some() {
            found.takes_value.extend(opt.names.iter().cloned());
        }
    }
    found
}

impl Report {
    /// Nothing could be read from the original's help: no judgment on tests is possible.
    pub fn nothing_found(&self) -> bool {
        self.old.options.is_empty()
    }

    /// For people.
    pub fn text(&self) -> String {
        let mut out = String::new();
        let line = |out: &mut String, s: String| {
            out.push_str(&s);
            out.push('\n');
        };
        line(
            &mut out,
            bold(&if self.port_read {
                format!(
                    "options: {} documented by the original, {} by the port",
                    self.old.options.len(),
                    self.new.options.len()
                )
            } else {
                format!(
                    "options: {} documented by the original",
                    self.old.options.len()
                )
            }),
        );
        for (who, side) in [("original", &self.old), ("port", &self.new)] {
            if !side.unread.is_empty() {
                line(
                    &mut out,
                    yellow(&format!(
                        "{} line(s) of the {who}'s help start like an option and could not be understood:",
                        side.unread.len()
                    )),
                );
                for l in side.unread.iter().take(SHOWN) {
                    line(&mut out, format!("    {}", dim(l)));
                }
                if side.unread.len() > SHOWN {
                    line(
                        &mut out,
                        format!("    … and {} more", side.unread.len() - SHOWN),
                    );
                }
            }
        }
        for note in &self.notes {
            line(&mut out, yellow(note));
        }
        self.differences(&mut out);
        self.coverage(&mut out);
        out
    }

    fn differences(&self, out: &mut String) {
        if !self.missing_in_port.is_empty() {
            out.push_str(&format!(
                "{}\n    {}\n",
                yellow("documented by the original and not by the port (is it implemented?):"),
                self.missing_in_port.join(" ")
            ));
        }
        if !self.only_in_port.is_empty() {
            out.push_str(&format!(
                "documented by the port and not by the original:\n    {}\n",
                self.only_in_port.join(" ")
            ));
        }
    }

    fn coverage(&self, out: &mut String) {
        if self.nothing_found() {
            return;
        }
        if self.untested.is_empty() {
            out.push_str(
                "every option of the original is run by a case or by `[diff.fuzz] args`\n",
            );
        } else {
            out.push_str(&format!(
                "{}\n",
                yellow(&format!(
                    "{} option(s) of the original that no case and no `[diff.fuzz] args` runs:",
                    self.untested.len()
                ))
            ));
            for opt in &self.untested {
                out.push_str(&format!("    {}\n", describe(opt)));
            }
        }
        if !self.only_fuzzed.is_empty() {
            let names: Vec<String> = self
                .only_fuzzed
                .iter()
                .map(|o| o.names.join(", "))
                .collect();
            out.push_str(&format!(
                "run only with `--fuzz`, which is random: {}\n",
                names.join("; ")
            ));
        }
        if !self.information_skipped.is_empty() {
            out.push_str(&dim(&format!(
                "left out: {} (help and version are not counted: each program may word them its own way)\n",
                self.information_skipped.join(" ")
            )));
        }
        if let Some(list) = &self.suggestion {
            out.push_str(
                "\nto run them with `--fuzz`, add to the `[diff.fuzz] args` you have (a case is stronger: it always runs):\n\n",
            );
            out.push_str(list);
            if self.untested.iter().any(suggest::may_write) {
                out.push_str(&yellow(
                    "\nwarning: the entries marked may write or delete files. `--fuzz` runs the options on your corpus; run them on a copy.\n",
                ));
            }
        }
    }
}

/// `-f, --file FILE  what it does`
fn describe(opt: &Opt) -> String {
    let mut line = opt.names.join(", ");
    if let Some(value) = &opt.value {
        line.push(' ');
        line.push_str(value);
    }
    if !opt.text.is_empty() {
        let short: String = opt.text.chars().take(60).collect();
        line.push_str(&dim(&format!("  {short}")));
    }
    line
}

/// `cargo riir options`. Exit 0 unless the help could not be run (before the port exists, the
/// original's is enough without `fail_on_untested`), or `fail_on_untested` and
/// there are options that nothing runs (or none could be read, so nothing is known to be run).
pub fn run(path: &Path, json: bool, fail_on_untested: bool) -> Result<ExitCode> {
    let file = if path.is_dir() {
        path.join(contract::FILE)
    } else {
        path.to_path_buf()
    };
    let opts = contract::load(&file)?;
    if opts.help.is_none() {
        bail!(
            "{} has no `help` in [diff]: add `help = \"--help\"` (or `help = {{ old = \"-h\", new = \"--help\" }}`) so that both programs can be asked for their options",
            file.display()
        );
    }
    let old = diff::run_help(&opts, diff::Side::Old).context("the original's help")?;
    // The cases are written before the port: then the original says what they have to cover.
    let (new, why) = match diff::run_help(&opts, diff::Side::New) {
        Ok(text) => (Some(text), None),
        Err(e) if e.is::<diff::NotThere>() => (None, Some(e)),
        Err(e) => return Err(e.context("the port's help")),
    };
    let mut report = analyze(&old, new.as_deref(), &opts);
    if let Some(why) = &why {
        report.notes.push(format!(
            "the port was not read, so nothing is said about it. If it exists by now, correct this: {why:#}"
        ));
    }
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print!("{}", report.text());
    }
    if !fail_on_untested {
        return Ok(ExitCode::SUCCESS);
    }
    if !report.untested.is_empty() || report.nothing_found() {
        return Ok(ExitCode::from(1));
    }
    // A build that can fail is about a port, and nothing was asked to this one.
    why.map_or(Ok(ExitCode::SUCCESS), |e| Err(e.context("the port's help")))
}
