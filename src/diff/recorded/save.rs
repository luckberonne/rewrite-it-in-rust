//! `cargo riir diff --save-old FILE`: run the original on every case and write down its answers.
//!
//! All or nothing: a case where the original breaks, or changes its answer, would turn into the truth
//! that every port gets compared with. So each case runs at least twice, in another directory and
//! in another second, and one that can't be trusted leaves the file as it was.

use super::check::{compared_files, describe, sources};
use super::files::{Modes, record};
use super::format::{Case, Contents, Header, Recorded, Source, VERSION, check_version};
use super::{original, platform, run_old, shown};
use crate::diff::accept::KILLED;
use crate::diff::cases::{accept_for, build_cases};
use crate::diff::compare::{changed_between_runs, leaves_nothing, prepare};
use crate::diff::exec::{RunOutput, at, broken, exit_name, quoted_placeholder};
use crate::diff::files::{Files, OUT};
use crate::diff::mask::Side;
use crate::diff::notes::{SUGGESTED, suggested_toml};
use crate::diff::progress::Count;
use crate::diff::quiet::last_error;
use crate::diff::read_only::{self, ReadOnly};
use crate::diff::report::uncompared;
use crate::diff::watch::{Changes, Watch};
use crate::diff::{CaseSpec, DiffOptions, suggest};
use crate::status::{now, utc};
use anyhow::{Context, Result, anyhow, bail};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

/// What `--save-old` wrote.
#[derive(Debug, Clone)]
pub struct Saved {
    pub file: String,
    pub cases: usize,
    pub bytes: usize,
    /// How many times each case ran.
    pub runs: usize,
    /// What to look at before relying on it.
    pub notes: Vec<String>,
}

/// More than a second between two runs of a case: an output with the time in it has to change.
const APART: Duration = Duration::from_millis(1100);

/// Run the original on every case of the contract and write what it answers in `to`, a path that
/// starts at the current directory. The port does not run.
pub fn save_old(opts: &DiffOptions, to: &Path) -> Result<Saved> {
    if opts.select.narrows() || opts.fuzz > 0 {
        bail!(
            "--save-old records every case of the contract and nothing else: leave out --case, \
             --failed, --fail-fast and --fuzz"
        );
    }
    // The port may not exist yet, and it is no reason to record or not.
    let opts = &DiffOptions {
        new: opts.old.clone(),
        ..opts.clone()
    };
    if let Some(it) = quoted_placeholder(&opts.old) {
        bail!("don't put quotes around {it}: the path is already passed safely quoted");
    }
    let to = &absolute(to);
    let name = shown(opts, to);
    check_target(opts, to, &name)?;

    let Steady {
        files: _files,
        specs,
        about,
        sources,
        first,
        runs,
        changes,
        read_only,
    } = steady(opts)?;

    let mut notes = notes(opts, &specs, &first);
    notes.extend(uncompared(&changes.files, &changes.new_beside_inputs));
    let contents = Contents {
        header: header(opts),
        sources,
        cases: answers(opts, &specs, about, first)?,
    };
    let text = contents.write()?;
    // The original may be gone when somebody finds out that the file can't be read.
    if Contents::read(&text).ok().as_ref() != Some(&contents) {
        bail!("not recorded: the recording does not read back as it was written. This is a bug");
    }
    notes.extend(too_big(&contents, text.len()));
    // Again, right before the only thing that is written.
    read_only.check()?;
    if opts.inputs_read_only {
        notes.push(read_only::note().to_string());
    }
    replace(to, &text)?;
    Ok(Saved {
        file: name,
        cases: specs.len(),
        bytes: text.len(),
        runs,
        notes,
    })
}

/// The original ran on every case, more than once, and answered the same.
pub(super) struct Steady<'a> {
    /// The first answers can be files, which last as long as this.
    files: Files<'a>,
    pub specs: Vec<CaseSpec>,
    about: Vec<Case>,
    sources: Vec<Source>,
    first: Vec<RunOutput>,
    pub runs: usize,
    changes: Changes,
    read_only: ReadOnly,
}

/// How the reasons not to trust an original start.
pub(super) const REFUSED: &str = "not recorded: ";

/// Run every case of the contract on the original, and refuse one that breaks or changes its answer.
pub(super) fn steady(opts: &DiffOptions) -> Result<Steady<'_>> {
    let specs = build_cases(opts)?;
    let read_only = ReadOnly::before(opts, &specs);
    // Before anything runs: this is what the original is about to read.
    let about: Vec<Case> = specs
        .iter()
        .map(|case| describe(case, opts))
        .collect::<Result<_>>()?;
    let sources = sources(opts)?;
    let watch = Watch::new(opts, &specs);
    let started = Instant::now();
    let runs = opts.runs.max(2);
    let mut progress = Count::new();
    let files = Files::new(opts, &specs)?;
    let first: Vec<RunOutput> = specs
        .iter()
        .enumerate()
        .map(|(index, case)| {
            progress.step(index, specs.len(), 1, runs);
            let original = original(case, opts, &read_only);
            run_old(&files, "old-0", case, index, opts, original.as_ref())
        })
        .collect();
    let answered = check_answers(opts, &specs, &first, &files).and_then(|()| {
        for round in 1..runs {
            if round == 1 {
                thread::sleep(APART.saturating_sub(started.elapsed()));
            }
            check_again(
                opts,
                &specs,
                &first,
                (round, runs),
                &mut progress,
                &read_only,
            )?;
        }
        Ok(())
    });
    // An input that was written explains any answer: said instead of it.
    read_only.check()?;
    answered?;
    let changes = watch.changes();
    if let Some(input) = changes.inputs.first() {
        bail!(
            "not recorded: the original changes `{input}`, which other runs read, so what it answers \
             depends on what ran before. Restore the file, and let the command work on a copy in {{out}}"
        );
    }
    Ok(Steady {
        files,
        specs,
        about,
        sources,
        first,
        runs,
        changes,
        read_only,
    })
}

/// Git keeps every version of a file forever, and a review shows none of this one.
const BIG: usize = 5_000_000;

/// A word on a recording that is a burden to the repository, with the cases that make it one.
fn too_big(contents: &Contents, bytes: usize) -> Option<String> {
    if bytes < BIG {
        return None;
    }
    let size = |c: &Recorded| {
        c.stdout.len() + c.stderr.len() + c.files.iter().map(|f| f.1.len()).sum::<usize>()
    };
    let mut cases: Vec<(usize, &str)> = contents
        .cases
        .iter()
        .map(|c| (size(c), c.case.name.as_str()))
        .collect();
    cases.sort_by(|a, b| b.cmp(a));
    let mb = |n: usize| format!("{}.{} MB", n / 1_000_000, n % 1_000_000 / 100_000);
    let most: Vec<String> = cases
        .iter()
        .take(3)
        .map(|(n, name)| format!("`{name}` ({})", mb(*n)))
        .collect();
    Some(format!(
        "It takes {}, and git keeps every version of it. The biggest: {}. Smaller inputs for those cases \
         usually show the same behaviour. If nobody needs to compare without the original, leave it out of \
         git: the contract's `old` command is enough.",
        mb(bytes),
        most.join(", ")
    ))
}

fn header(opts: &DiffOptions) -> Header {
    Header {
        version: VERSION,
        date: format!("{} UTC", utc(now())),
        platform: platform(),
        made_by: env!("CARGO_PKG_VERSION").to_string(),
        old: opts.old.clone(),
        clean_env: opts.clean_env,
        inputs_read_only: opts.inputs_read_only,
        env: opts.env.iter().cloned().collect(),
        files: compared_files(opts),
        fresh: opts.fresh,
    }
}

/// What goes in the file for each case.
fn answers(
    opts: &DiffOptions,
    specs: &[CaseSpec],
    about: Vec<Case>,
    first: Vec<RunOutput>,
) -> Result<Vec<Recorded>> {
    let modes = Modes::of_this_machine()?;
    let mut cases = Vec::with_capacity(specs.len());
    let mut problems = Vec::new();
    for ((spec, about), ran) in specs.iter().zip(about).zip(first) {
        let input = spec.input.as_deref();
        let input = input.map(|input| at(opts.dir.as_deref(), input));
        match record(&ran, modes, &opts.files, input.as_deref()) {
            Ok(files) => cases.push(Recorded {
                case: Case {
                    exit: ran.code,
                    signal: ran.signal,
                    ..about
                },
                stdout: ran.stdout,
                stderr: ran.stderr,
                files,
            }),
            Err(e) => problems.push((spec.name.as_str(), format!("{e:#}"))),
        }
    }
    refuse(&problems)?;
    Ok(cases)
}

fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Before anything runs. Refuse to write over something else, or where the recording would become one more input.
fn check_target(opts: &DiffOptions, to: &Path, name: &str) -> Result<()> {
    if to.is_dir() {
        bail!("{name} is a directory: name a file, such as {name}/original.jsonl");
    }
    for root in &opts.inputs {
        let inside = to.strip_prefix(absolute(&at(opts.dir.as_deref(), root)));
        let hidden = |path: &Path| {
            path.iter()
                .any(|part| part.to_string_lossy().starts_with('.'))
        };
        if inside.is_ok_and(|rest| !hidden(rest)) {
            bail!(
                "{name} is in `{}`, so it would be one more input: write it somewhere else",
                shown(opts, root)
            );
        }
    }
    // Now, and not once the original has run on everything.
    if let Some(parent) = to.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("cannot create {}", parent.display()))?;
    }
    match std::fs::read(to) {
        Ok(there) if there.is_empty() => Ok(()),
        // A damaged one can be replaced. A file that never was a recording is somebody's work.
        Ok(there) => match check_version(&String::from_utf8_lossy(&there)) {
            Ok(()) => Ok(()),
            Err(why) => bail!("not recorded: {name} is already there and {why}"),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("cannot read {name}")),
    }
}

/// Whether the first answer to each case can be the truth.
fn check_answers(
    opts: &DiffOptions,
    specs: &[CaseSpec],
    first: &[RunOutput],
    files: &Files<'_>,
) -> Result<()> {
    let mut problems = Vec::new();
    for (case, ran) in specs.iter().zip(first) {
        let unreadable = ran
            .files
            .errors
            .iter()
            .find(|(name, _)| opts.files.ignored(name, false).is_none());
        if let Some(problem) = broken("the original", ran) {
            problems.push((case.name.as_str(), problem));
        } else if crashed(ran) && !crash_is_accepted(opts, case) {
            problems.push((
                case.name.as_str(),
                format!(
                    "the original crashes ({}). Leave the case out or, if the port is right not to \
                     crash, compare both programs first and accept that difference with its \
                     `difference = \"…\"`",
                    exit_name(ran)
                ),
            ));
        } else if let Some((name, error)) = unreadable {
            let problem = format!("`{}` can't be read: {error}", name.show());
            problems.push((case.name.as_str(), problem));
        }
    }
    refuse(&problems)?;

    let silent = |ran: &RunOutput| ran.code != Some(0) && leaves_nothing(ran, opts);
    if let Some(ran) = first.first().filter(|_| first.iter().all(silent)) {
        let says = last_error(ran).map_or_else(String::new, |line| format!(" ({line})"));
        bail!(
            "not recorded: the original fails without output on every case{says}. Check the command and \
             the paths, or add an input that succeeds"
        );
    }
    let trees: Vec<_> = first.iter().map(|ran| &ran.files).collect();
    let outputs = files.outputs();
    if let Some(output) = outputs.iter().find(|output| !files.wrote(&trees, output)) {
        bail!("not recorded: {}", output.never_written());
    }
    Ok(())
}

/// Also when a shell says so: a program that ran out of memory has not answered.
fn crashed(ran: &RunOutput) -> bool {
    ran.signal.is_some() || ran.code == Some(KILLED)
}

/// The same rule as when both programs run: only an entry that pins the difference covers a crash.
fn crash_is_accepted(opts: &DiffOptions, case: &CaseSpec) -> bool {
    accept_for(opts, &case.name).is_some_and(|a| a.difference.is_some())
}

/// Run every case once more, each in a new directory, and compare it with its first run.
fn check_again(
    opts: &DiffOptions,
    specs: &[CaseSpec],
    first: &[RunOutput],
    (round, runs): (usize, usize),
    progress: &mut Count,
    read_only: &ReadOnly,
) -> Result<()> {
    let files = Files::new(opts, specs)?;
    let label = format!("old-{round}");
    let mut problems = Vec::new();
    let mut masks = Vec::new();
    for (index, (case, before)) in specs.iter().zip(first).enumerate() {
        progress.step(index, specs.len(), round + 1, runs);
        let original = original(case, opts, read_only);
        let again = run_old(&files, &label, case, index, opts, original.as_ref());
        // With the `[[diff.compare]]` entries of the case.
        let opts = &*opts.for_case(&case.name);
        let change = changed_between_runs("the original", before, &again, round + 1, opts);
        if let Some(change) = change {
            masks.extend(suggest::masks(&case.name, before, &again, opts));
            problems.push((case.name.as_str(), change));
        }
    }
    let own_out = if opts.old.contains(OUT) {
        "\nEach run gets its own {out}: what depends on that path can't be recorded"
    } else {
        ""
    };
    refuse(&problems).map_err(|e| match suggested_toml(&suggest::collect(masks)) {
        Some(entries) => anyhow!("{e}{own_out}\n\n{SUGGESTED}\n\n{entries}"),
        None => anyhow!("{e}{own_out}"),
    })
}

/// Nothing is written when one case has a problem.
fn refuse(problems: &[(&str, String)]) -> Result<()> {
    const SHOWN: usize = 5;
    if problems.is_empty() {
        return Ok(());
    }
    let mut text: Vec<String> = problems
        .iter()
        .take(SHOWN)
        .map(|(case, problem)| format!("\n  - `{case}`: {problem}"))
        .collect();
    if problems.len() > SHOWN {
        text.push(format!("\n  - and {} more", problems.len() - SHOWN));
    }
    bail!(
        "not recorded: the original can't be trusted on {} case(s){}",
        problems.len(),
        text.concat()
    )
}

/// Write it whole or not at all: this may be the only copy of what an original answered.
fn replace(to: &Path, text: &str) -> Result<()> {
    let cannot = || format!("cannot write {}", to.display());
    let name = to.file_name().with_context(cannot)?.to_string_lossy();
    let part = to.with_file_name(format!(".{name}.part"));
    std::fs::write(&part, text)
        .and_then(|()| std::fs::rename(&part, to))
        .with_context(cannot)
}

/// What to know before committing the file.
fn notes(opts: &DiffOptions, specs: &[CaseSpec], first: &[RunOutput]) -> Vec<String> {
    let mut notes = vec![
        "It has everything the original printed, also what the contract masks: check it for secrets \
         and personal data before you commit it."
            .to_string(),
    ];
    if !opts.clean_env {
        notes.push(
            "The answers may depend on the time zone, the language and the width of this machine. Set \
             `clean_env = true` in riir.toml and record again, or another machine may differ because \
             of that."
                .to_string(),
        );
    }
    for (what, needles) in local(opts) {
        let has_it = |ran: &RunOutput, needle: &str| {
            let stderr = if opts.compare_stderr {
                &ran.stderr[..]
            } else {
                &[]
            };
            [("stdout", &ran.stdout[..]), ("stderr", stderr)]
                .iter()
                .any(|(name, output)| {
                    contains(output, needle.as_bytes())
                        && prepare(output, name, Side::Old, opts)
                            .iter()
                            .any(|line| contains(line, needle.as_bytes()))
                })
        };
        // An answer that repeats its input says the same on any other day.
        let found: Vec<&CaseSpec> = specs
            .iter()
            .zip(first)
            .filter(|(case, ran)| {
                needles
                    .iter()
                    .any(|n| has_it(ran, n) && !is_given(case, opts, n.as_bytes()))
            })
            .map(|(case, _)| case)
            .collect();
        if let Some(case) = found.first() {
            notes.push(format!(
                "The original prints {what} in {} case(s), such as `{}`. A comparison somewhere else, \
                 or on another day, will differ there: mask it with [[diff.replace]], and there is no \
                 need to record again.",
                found.len(),
                case.name
            ));
        }
    }
    notes
}

/// Does the case itself have this text: in its arguments, its variables or the files it reads?
fn is_given(case: &CaseSpec, opts: &DiffOptions, needle: &[u8]) -> bool {
    let words = std::iter::once(&case.args)
        .chain(&case.steps)
        .chain(opts.env.iter().chain(&case.env).map(|(_, value)| value));
    let mut files = case.input.iter().chain(&case.stdin);
    words.into_iter().any(|w| contains(w.as_bytes(), needle))
        || files.any(|f| {
            std::fs::read(at(opts.dir.as_deref(), f)).is_ok_and(|text| contains(&text, needle))
        })
}

/// What an output can have that holds only here or only today.
fn local(opts: &DiffOptions) -> Vec<(&'static str, Vec<String>)> {
    let mut local = Vec::new();
    // `/` is in every output.
    if let Some(dir) = opts
        .dir
        .as_deref()
        .filter(|dir| dir.components().count() > 2)
    {
        local.push((
            "the path of this directory",
            vec![dir.display().to_string()],
        ));
    }
    local.push(("today's date", todays(now())));
    local
}

/// The dates that are today somewhere. A program prints the date of its time zone, which may not be
/// the date of UTC and which the standard library does not tell; zones go from 12 hours behind UTC
/// to 14 ahead.
fn todays(now: u64) -> Vec<String> {
    const HOUR: u64 = 3_600;
    let mut days = [now.saturating_sub(12 * HOUR), now, now + 14 * HOUR]
        .map(|at| utc(at).chars().take(10).collect::<String>())
        .to_vec();
    days.dedup();
    days
}

fn contains(text: &[u8], needle: &[u8]) -> bool {
    text.windows(needle.len()).any(|part| part == needle)
}
