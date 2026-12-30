//! `cargo riir diff --accept CASE --reason "…"`: write the `[[diff.accept]]` entry for a difference
//! somebody just looked at.
//!
//! The entry is appended as text. A contract is written by hand, with comments and its own layout,
//! and parsing and printing it again would lose them. So the file is only ever extended, and the
//! result is parsed before anything is written: it must be the contract the user had, plus one entry.

use crate::contract::{self, FILE, Overrides};
use crate::diff::{self, CaseResult, DiffOptions, Selection, clean};
use crate::ui::dim;
use anyhow::{Context, Result, bail};
use std::fs::OpenOptions;
use std::io::Write;
use std::path::{Path, PathBuf};

/// What `--accept` was given.
pub struct Request<'a> {
    pub case: &'a str,
    pub reason: &'a str,
    /// The contract to extend. Default: `./riir.toml`.
    pub config: Option<&'a Path>,
    /// How many lines of the difference to show.
    pub show: usize,
}

/// Run the case, show how it differs, and append the entry that accepts that difference.
pub fn accept(req: &Request<'_>) -> Result<()> {
    let reason = req.reason.trim();
    if reason.is_empty() {
        bail!("--accept needs a --reason that says why this difference is fine");
    }
    let path = contract_path(req.config)?;
    let text = std::fs::read_to_string(&path)
        .with_context(|| format!("cannot read {}", path.display()))?;
    // That trial comes after every case, so all of them run.
    let broken = req.case.starts_with(diff::BROKEN_OUTPUT);
    let cases = match broken {
        true => Vec::new(),
        false => vec![req.case.to_string()],
    };
    let opts = contract::resolve(Overrides {
        config: Some(path.clone()),
        select: Selection {
            cases,
            ..Selection::default()
        },
        ..Overrides::default()
    })?;
    let mut report = diff::run(&opts)?;
    if broken {
        report.cases.retain(|c| c.input == req.case);
        if report.cases.is_empty() {
            bail!(
                "`{}` does not differ, or `broken_output` in [diff] does not ask for it",
                req.case
            );
        }
    }
    let (case, difference) = judge(&report.cases, req.case, &opts)?;
    let block = block(&case.input, reason, &difference);
    let new_text = append(&text, &block);
    check(&opts, &text, &new_text, &case.input)?;
    diff::print(&report, req.show);
    println!("Accepting this, in {}:\n", path.display());
    println!("{}\n", block.join("\n"));
    write_atomic(&path, &text, &new_text)?;
    eprintln!("{}", dim(&format!("added to {}", path.display())));
    Ok(())
}

fn contract_path(config: Option<&Path>) -> Result<PathBuf> {
    let path = config.map_or_else(|| PathBuf::from(FILE), Path::to_path_buf);
    if !path.is_file() {
        bail!(
            "there is no {} to write the entry to: --accept extends the contract, so it needs one (--config FILE)",
            path.display()
        );
    }
    // Replacing the file by rename would get past a read-only mark that a person put there.
    if std::fs::metadata(&path)?.permissions().readonly() {
        bail!(
            "{} is read-only: --accept will not write to it (make it writable if you mean to)",
            path.display()
        );
    }
    Ok(path)
}

/// The only case that ran, and the difference to pin, or why this case cannot be accepted.
fn judge<'a>(
    cases: &'a [CaseResult],
    name: &str,
    opts: &DiffOptions,
) -> Result<(&'a CaseResult, String)> {
    let [case] = cases else {
        bail!(
            "`{name}` is {} cases: --accept takes one case, by its exact name",
            cases.len()
        );
    };
    if clean(&case.input) != clean(name) {
        bail!(
            "`{name}` is not a case name: did you mean `{}`?",
            case.input
        );
    }
    if case.fuzz.is_some() {
        bail!(
            "`{name}` is a generated input: accept the corpus case it came from, or add it to the corpus"
        );
    }
    if let Some(limit) = &case.limit {
        bail!(
            "`{name}` was not compared: both programs hit the same limit ({limit}), so there is no difference to accept"
        );
    }
    if case.ok {
        bail!("`{name}` matches: there is no difference to accept");
    }
    if case.unstable {
        bail!(
            "`{name}` is unstable: a program answered differently when it ran again, so there is no one difference to accept"
        );
    }
    let Some(difference) = case.difference.clone() else {
        let why = case
            .problems
            .first()
            .map_or("the run did not finish", |s| s);
        bail!(
            "`{name}` did not run properly ({why}): fix that first, an accepted difference needs a clean run"
        );
    };
    if let Some(entry) = opts.accept.iter().find(|a| clean(&a.case) == clean(name)) {
        if case.accepted.is_some() {
            bail!("`{name}` is already accepted for this difference ({difference})");
        }
        bail!(
            "`{name}` has an [[diff.accept]] entry ({}) that does not cover this difference: change its `difference` to \"{difference}\" if this one is fine too",
            entry.reason
        );
    }
    Ok((case, difference))
}

/// The lines of the entry.
fn block(case: &str, reason: &str, difference: &str) -> Vec<String> {
    vec![
        "[[diff.accept]]".to_string(),
        format!("case = {}", quote(case)),
        format!("reason = {}", quote(reason)),
        format!("difference = {}", quote(difference)),
    ]
}

/// A TOML basic string. Always escaped the same way, whatever the text holds.
fn quote(text: &str) -> String {
    let mut out = String::from("\"");
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04X}", u32::from(c))),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `text` with the entry after it. What was there is kept byte for byte: the line ending of the last
/// line is the one used, and a file with no final newline still has none.
fn append(text: &str, block: &[String]) -> String {
    let eol = line_ending(text);
    let ended = text.is_empty() || text.ends_with('\n');
    let mut out = text.to_string();
    if !ended {
        out.push_str(eol);
    }
    // A table header ends whatever table the file was in, so the entry can go straight after it.
    if !text.is_empty() && !text.ends_with("\n\n") && !text.ends_with("\r\n\r\n") {
        out.push_str(eol);
    }
    out.push_str(&block.join(eol));
    if ended {
        out.push_str(eol);
    }
    out
}

/// `\r\n` when the last line ends with it, or the last line break there is; else `\n`.
fn line_ending(text: &str) -> &'static str {
    match text.rfind('\n') {
        Some(i) if text[..i].ends_with('\r') => "\r\n",
        _ => "\n",
    }
}

/// The new text is the old contract plus the entry, and nothing else changed. A contract that writes
/// `accept` as an inline array, for one, cannot take a `[[diff.accept]]` table.
fn check(opts: &DiffOptions, old: &str, new: &str, case: &str) -> Result<()> {
    let dir = opts.dir.clone().unwrap_or_default();
    let before = contract::parse(old, dir.clone())?;
    let after = contract::parse(new, dir).context(
        "the entry does not fit in this contract (does it write `accept` another way than [[diff.accept]]?), so nothing was written",
    )?;
    let mut rest = after.clone();
    let last = rest.accept.pop();
    let added = last.is_some_and(|a| a.case == case);
    if !added || format!("{before:?}") != format!("{rest:?}") {
        bail!("adding the entry would change the contract in another way, so nothing was written");
    }
    Ok(())
}

/// Write `new` next to `path` and rename it over: a reader sees the old file or the new one. A
/// symlink is followed, so it stays a link to the file that changes. Refuses if the file changed
/// since it was read.
fn write_atomic(path: &Path, old: &str, new: &str) -> Result<()> {
    let real = std::fs::canonicalize(path)
        .with_context(|| format!("cannot resolve {}", path.display()))?;
    let name = real
        .file_name()
        .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let tmp = real.with_file_name(format!(".{name}.accept-{}.tmp", std::process::id()));
    let result = stage(&real, &tmp, old, new).and_then(|()| {
        std::fs::rename(&tmp, &real).with_context(|| format!("cannot replace {}", real.display()))
    });
    if result.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    result
}

fn stage(real: &Path, tmp: &Path, old: &str, new: &str) -> Result<()> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(tmp)
        .with_context(|| format!("cannot create {}", tmp.display()))?;
    file.write_all(new.as_bytes())?;
    file.sync_all()?;
    drop(file);
    std::fs::set_permissions(tmp, std::fs::metadata(real)?.permissions())?;
    if std::fs::read_to_string(real)? != old {
        bail!(
            "{} changed while the case ran: nothing was written, run it again",
            real.display()
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines() -> Vec<String> {
        block("a", "r", "0123456789abcdef")
    }

    #[test]
    fn quotes_what_toml_needs_quoted() {
        assert_eq!(quote("a\"b\\c\nd\u{1}é"), "\"a\\\"b\\\\c\\nd\\u0001é\"");
    }

    #[test]
    fn keeps_the_text_and_its_line_endings() {
        let out = append("[diff]\r\nold = 'a'\r\n", &lines());
        assert!(out.starts_with("[diff]\r\nold = 'a'\r\n\r\n[[diff.accept]]\r\n"));
        assert!(out.ends_with("difference = \"0123456789abcdef\"\r\n"));
        assert!(!out.replace("\r\n", "").contains('\r'));
    }

    #[test]
    fn a_missing_final_newline_stays_missing() {
        let out = append("x = 1 # c", &lines());
        assert!(out.starts_with("x = 1 # c\n\n[[diff.accept]]\n"));
        assert!(out.ends_with("difference = \"0123456789abcdef\""));
    }

    #[test]
    fn a_blank_line_is_not_doubled() {
        let out = append("x = 1\n\n", &lines());
        assert!(out.starts_with("x = 1\n\n[[diff.accept]]"));
    }
}
