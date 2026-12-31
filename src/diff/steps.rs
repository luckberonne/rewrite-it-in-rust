//! Cases with a preparation and several steps: `before = "git init -q"`, `steps = ["add x", "list"]`.
//!
//! `before` runs once in the directory of each run, before the program, and is not timed. The steps
//! are arguments of the program, run one after the other in that same directory. What each step
//! printed goes into one output with a line before it, `== step 2: list (exit 0) ==`, so a step that
//! exits differently, or prints something else, differs at that line, and the rest of the tool
//! (repeated runs, recordings, accept pins) treats it as the output of the case. The report names
//! the step.

use super::accept::{KILLED, PANIC};
use super::compare::{compared, difference, prepare};
use super::exec::{CaseRun, MAX_OUTPUT, RunOutput, broken, exit_name, run_one};
use super::files::Place;
use super::fresh;
use super::mask::Side;
use super::quiet::last_error;
use super::time::Limit;
use super::{CaseSpec, DiffOptions, FirstDiff};
use anyhow::{Result, bail};
use std::borrow::Cow;
use std::collections::BTreeSet;
use std::time::Duration;

/// Starts the line before what a step printed.
const MARK: &[u8] = b"== step ";

/// What the programs printed, without our lines: the step markers and the note about a missing
/// newline. Everything that asks whether anything was compared has to look at this.
pub(super) fn printed(output: &[u8], stepped: bool) -> Cow<'_, [u8]> {
    if !stepped {
        return Cow::Borrowed(output);
    }
    let ours = |line: &[u8]| {
        (line.starts_with(MARK) && line.ends_with(b" =="))
            || line == b"\\ no newline at the end of the output"
    };
    let kept: Vec<&[u8]> = output
        .split_inclusive(|b| *b == b'\n')
        .filter(|l| !ours(l.strip_suffix(b"\n").unwrap_or(l)))
        .collect();
    Cow::Owned(kept.concat())
}

/// What is wrong with `before` and `steps` before anything runs.
pub(super) fn check(opts: &DiffOptions, cases: &[CaseSpec]) -> Result<()> {
    let uses = opts.before.is_some()
        || cases
            .iter()
            .any(|c| c.before.is_some() || !c.steps.is_empty());
    if uses && !opts.fresh {
        bail!(
            "`before` and `steps` need `cwd = \"fresh\"`: they run in the directory of each run, \
             and in the project they would change it for everything that comes after"
        );
    }
    for case in cases.iter().filter(|c| !c.steps.is_empty()) {
        let own = opts.for_case(&case.name);
        let outputs = ["stdout", "stderr"];
        if let Some(output) = outputs.into_iter().find(|o| own.compare_as(o).is_some()) {
            bail!(
                "case `{}`: a `[[diff.compare]]` rule for {output} can't apply to a case with steps: \
                 the output holds the lines that name the steps, so it is not JSON, and the rule would \
                 quietly compare text instead. Limit the rule to other cases with `case = \"…\"`",
                case.name
            );
        }
    }
    for case in cases {
        let name = &case.name;
        if !case.steps.is_empty()
            && (!case.args.is_empty() || case.input.is_some() || case.stdin.is_some())
        {
            bail!(
                "case `{name}`: `steps` replaces `args`, and can't be combined with `input` or \
                 `stdin`: put the files in a `fixture`"
            );
        }
        let fixture = fresh::fixture_of(case, opts);
        let lines = case.steps.iter().chain(before_of(case, opts));
        let prepared = before_of(case, opts).is_some();
        for line in lines {
            fresh::relative_paths(&format!("case `{name}`"), line, opts, fixture, prepared)?;
        }
    }
    Ok(())
}

/// The line that prepares the directory of a case, if any: the case's own wins.
pub(super) fn before_of<'a>(case: &'a CaseSpec, opts: &'a DiffOptions) -> Option<&'a String> {
    case.before
        .as_ref()
        .or(opts.before.as_ref())
        .filter(|line| !line.trim().is_empty())
}

/// One run of a program on a case: its `before`, then its steps, or just the program.
pub(super) fn run(
    template: &str,
    case: &CaseSpec,
    limit: Limit,
    opts: &DiffOptions,
    place: &Place,
) -> RunOutput {
    if let Some(line) = before_of(case, opts)
        && let Err(e) = setup(line, case, limit, opts, place)
    {
        return RunOutput::failed(e);
    }
    if case.steps.is_empty() {
        return run_one(template, case, limit, opts, place);
    }
    run_steps(template, case, limit, opts, place)
}

/// Run `before`. Anything but success is the contract's fault, never something to compare.
fn setup(
    line: &str,
    case: &CaseSpec,
    limit: Limit,
    opts: &DiffOptions,
    place: &Place,
) -> std::result::Result<(), String> {
    let bare = CaseSpec {
        name: case.name.clone(),
        env: case.env.clone(),
        unset: case.unset.clone(),
        // `{}` and `$RIIR_INPUT` name the file of the case, as they do in the program.
        input: case.input.clone(),
        ..CaseSpec::default()
    };
    // Its output is not the one that is broken.
    let whole = DiffOptions {
        stdout: None,
        ..opts.clone()
    };
    let r = run_one(line, &bare, limit, &whole, place);
    let problem = broken("`before`", &r).or_else(|| match (r.code, r.signal) {
        (Some(0), None) => None,
        _ => Some(format!("`before` ended with exit {}", exit_name(&r))),
    });
    match problem {
        None => Ok(()),
        Some(problem) => {
            let said = last_error(&r).map(|l| format!(": {l}")).unwrap_or_default();
            Err(format!(
                "the preparation failed, so nothing was compared. `before = \"{line}\"`: {problem}{said}"
            ))
        }
    }
}

/// How a step is called in reports. An empty one runs the program without arguments.
fn named(step: &str) -> &str {
    if step.trim().is_empty() {
        "(no arguments)"
    } else {
        step
    }
}

/// What a step looks like in the output.
fn marker(n: usize, step: &str, exit: Option<&str>) -> String {
    let step = named(step).replace('\n', " ");
    match exit {
        Some(exit) => format!("== step {n}: {step} (exit {exit}) ==\n"),
        None => format!("== step {n}: {step} ==\n"),
    }
}

/// What a program printed, with each line that could pass for ours (a marker, or the note about a
/// missing newline) given a backslash in front. A program that prints `== step 2: x (exit 0) ==`
/// would otherwise move the exit status of a step, or hide a difference between the two programs
/// behind a line that both outputs have. With this, every marker in an output is one we wrote.
fn escaped(data: &[u8]) -> Cow<'_, [u8]> {
    let ours = |line: &[u8]| line.starts_with(MARK) || line.starts_with(b"\\");
    if !data.split(|b| *b == b'\n').any(ours) {
        return Cow::Borrowed(data);
    }
    let mut out = Vec::with_capacity(data.len() + 8);
    for line in data.split_inclusive(|b| *b == b'\n') {
        if ours(line) {
            out.push(b'\\');
        }
        out.extend_from_slice(line);
    }
    Cow::Owned(out)
}

/// Add what a step printed, and a line before it. A last line without a newline is said, or the
/// next marker would hide that it was missing.
fn append(into: &mut Vec<u8>, marker: &str, data: &[u8]) {
    into.extend_from_slice(marker.as_bytes());
    into.extend_from_slice(&escaped(data));
    if !data.is_empty() && !data.ends_with(b"\n") {
        into.extend_from_slice(b"\n\\ no newline at the end of the output\n");
    }
}

fn run_steps(
    template: &str,
    case: &CaseSpec,
    limit: Limit,
    opts: &DiffOptions,
    place: &Place,
) -> RunOutput {
    let mut all = RunOutput {
        stdout: Vec::new(),
        stderr: Vec::new(),
        code: None,
        signal: None,
        truncated: false,
        timed_out: None,
        elapsed: Duration::ZERO,
        spawn_error: None,
        lingers: None,
        files: super::tree::Tree::default(),
        spelled: BTreeSet::new(),
        stepped: true,
    };
    for (i, step) in case.steps.iter().enumerate() {
        let own = CaseSpec {
            args: step.clone(),
            steps: Vec::new(),
            ..case.clone()
        };
        let r = run_one(template, &own, limit, opts, place);
        let n = i + 1;
        append(
            &mut all.stdout,
            &marker(n, step, Some(&exit_name(&r))),
            &r.stdout,
        );
        append(&mut all.stderr, &marker(n, step, None), &r.stderr);
        all.elapsed += r.elapsed;
        all.code = r.code;
        all.signal = r.signal;
        all.truncated |= r.truncated || all.stdout.len() > MAX_OUTPUT;
        let stop = broken("", &r).is_some() || all.truncated;
        all.timed_out = all.timed_out.or(r.timed_out);
        all.lingers = all.lingers.or(r.lingers);
        all.spawn_error = all.spawn_error.or(r.spawn_error);
        // What follows would run in a directory the failed step left in an unknown state.
        if stop {
            break;
        }
    }
    all
}

/// Which step a line of an output belongs to, and which line of it, from 1: the line of the step's
/// own output. 0 is the line that names the step.
fn step_at(lines: &[Vec<u8>], index: usize) -> Option<(usize, usize)> {
    let at = lines
        .iter()
        .take(index + 1)
        .rposition(|l| l.starts_with(MARK))?;
    let n = std::str::from_utf8(lines[at].strip_prefix(MARK)?)
        .ok()?
        .split(':')
        .next()?
        .parse()
        .ok()?;
    Some((n, index - at))
}

/// What a marker says about the exit of its step.
fn exit_of(line: &[u8]) -> String {
    let text = String::from_utf8_lossy(line);
    text.rsplit_once("(exit ")
        .and_then(|(_, rest)| rest.strip_suffix(") =="))
        .unwrap_or("?")
        .to_string()
}

/// Why a case with steps fails: the first output that differs, in the step where it does.
pub(super) fn problems(run: &CaseRun, opts: &DiffOptions) -> (Vec<String>, Option<FirstDiff>) {
    let mut problems = Vec::new();
    let mut first = None;
    // Read before any mask: a pattern such as `\d+` would hide the exit status of every step.
    let exit_problem = exit_difference(run);
    problems.extend(exit_problem.clone());
    for (stream, old, new) in compared(run, opts) {
        let Some(mut d) = difference(stream, old, new, opts) else {
            continue;
        };
        let (lines_old, lines_new) = (
            prepare(old, stream, Side::Old, opts),
            prepare(new, stream, Side::New, opts),
        );
        let index = d.line.saturating_sub(1);
        let Some((n, line)) = step_at(&lines_old, index) else {
            problems.push(format!("{stream} {}", d.differs()));
            first.get_or_insert(d);
            continue;
        };
        let name = run.steps.get(n - 1).map_or("?", |s| named(s));
        let label = format!("step {n} `{name}`");
        let marks = |lines: &[Vec<u8>]| lines.get(index).is_some_and(|l| l.starts_with(MARK));
        if line == 0 && stream == "stdout" && marks(&lines_old) && marks(&lines_new) {
            if exit_problem.is_some() {
                // Said already, from the raw output.
                d.stream = format!("{label} exit status");
                first.get_or_insert(d);
                continue;
            }
            let exits = |lines: &[Vec<u8>]| exit_of(&lines[index]);
            problems.push(format!(
                "{label} exit status differs: old {}, new {}",
                exits(&lines_old),
                exits(&lines_new)
            ));
            d.stream = format!("{label} exit status");
        } else {
            d.line = line.max(1);
            d.stream = format!("{label} {stream}");
            problems.push(format!("{} {}", d.stream, d.differs()));
        }
        first.get_or_insert(d);
    }
    (problems, first)
}

/// The exit status of every step, from the output as it was printed.
fn exits(out: &[u8]) -> Vec<String> {
    out.split(|b| *b == b'\n')
        .filter(|l| l.starts_with(MARK))
        .map(exit_of)
        .collect()
}

/// How both programs ended one step.
pub(super) struct StepExit {
    /// From 1.
    n: usize,
    step: String,
    pub(super) old: String,
    pub(super) new: String,
}

/// The steps that both programs ran. Empty for a case without steps: its exit status is the run's.
pub(super) fn step_exits(run: &CaseRun) -> Vec<StepExit> {
    if run.steps.is_empty() {
        return Vec::new();
    }
    let pairs = exits(&run.old.stdout)
        .into_iter()
        .zip(exits(&run.new.stdout));
    pairs
        .zip(&run.steps)
        .enumerate()
        .map(|(i, ((old, new), step))| StepExit {
            n: i + 1,
            step: step.clone(),
            old,
            new,
        })
        .collect()
}

/// `exit_name` of a program that a signal ended, or an exception on Windows.
fn is_signal(exit: &str) -> bool {
    exit.starts_with("signal ") || exit.starts_with("0x")
}

impl StepExit {
    pub(super) fn old_crashes(&self) -> bool {
        is_signal(&self.old)
    }

    pub(super) fn both_crash(&self) -> bool {
        is_signal(&self.old) && is_signal(&self.new)
    }

    /// How the port died in this step, as `accept` tells it of a whole case.
    pub(super) fn crash(&self) -> Option<String> {
        let only_new = |code: i32| self.new == code.to_string() && self.old != self.new;
        let how = if is_signal(&self.new) {
            format!("crashes ({})", self.new)
        } else if only_new(PANIC) {
            format!("panics (exit {PANIC})")
        } else if only_new(KILLED) {
            format!("was killed (exit {KILLED})")
        } else {
            return None;
        };
        Some(format!("{how} in {}", self.label()))
    }

    pub(super) fn label(&self) -> String {
        format!("step {} `{}`", self.n, named(&self.step))
    }

    /// The step ends differently, and a mask of the contract covers one of the two exits: the lines
    /// under comparison do not say which they were.
    pub(super) fn hidden(&self, opts: &DiffOptions) -> bool {
        let covered = |exit: &str, side: Side| {
            let line = marker(self.n, &self.step, Some(exit));
            let shown = prepare(line.as_bytes(), "stdout", side, opts);
            shown.first().is_none_or(|l| exit_of(l) != exit)
        };
        self.old != self.new && (covered(&self.old, Side::Old) || covered(&self.new, Side::New))
    }
}

/// The first step that exits differently in the two programs, from the output as it was printed.
fn exit_difference(run: &CaseRun) -> Option<String> {
    let (old, new) = (exits(&run.old.stdout), exits(&run.new.stdout));
    let at = (0..old.len().max(new.len())).find(|i| old.get(*i) != new.get(*i))?;
    let name = run.steps.get(at).map_or("?", |s| named(s));
    let shown = |e: &[String]| e.get(at).cloned().unwrap_or_else(|| "not run".to_string());
    Some(format!(
        "step {} `{name}` exit status differs: old {}, new {}",
        at + 1,
        shown(&old),
        shown(&new)
    ))
}
