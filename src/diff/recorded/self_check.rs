//! `cargo riir diff --self-check`: the original against itself, before its cases are pinned.
//!
//! A driver that prints a path, an address or the order of a set, or that breaks on an input nobody
//! thought of, is found by the gate once a port exists, when the rules are frozen and only a person
//! can change them. So the original plays both parts first: on the cases, more than a second apart,
//! and then on generated inputs like the ones the gate makes. Whatever differs is not the port's.

use super::save::{REFUSED, steady};
use crate::diff::cases::accept_for;
use crate::diff::compare::BOTH_CRASHED;
use crate::diff::read_only;
use crate::diff::{CaseResult, CaseSpec, DiffOptions, DiffReport, FileProblem, Known, run};
use anyhow::Result;
use serde::Serialize;

/// Generated inputs when nobody says how many: as many as `gate`.
pub const FUZZ: usize = 200;

#[derive(Debug, Serialize)]
pub struct SelfCheck {
    /// The gate would find nothing to blame on the original.
    pub steady: bool,
    pub cases: usize,
    /// How many times each case ran.
    pub runs: usize,
    /// Inputs that the original answered in two ways: `report` shows them.
    pub two_ways: usize,
    /// Why it is not steady, or what a gate with these cases would not accept.
    pub problems: Vec<String>,
    /// Not a problem, and good to know before pinning.
    pub notes: Vec<String>,
    /// The generated inputs, once the cases are steady. Both sides are the original.
    pub report: Option<DiffReport>,
}

pub fn self_check(opts: &DiffOptions) -> Result<SelfCheck> {
    let fuzz = if opts.fuzz == 0 { FUZZ } else { opts.fuzz };
    let mut opts = DiffOptions {
        new: opts.old.clone(),
        old_recorded: None,
        // The lists are about the port.
        known: Known::default(),
        fuzz: 0,
        ..opts.clone()
    };
    let mut out = SelfCheck {
        steady: false,
        cases: 0,
        runs: opts.runs.max(2),
        two_ways: 0,
        problems: Vec::new(),
        notes: Vec::new(),
        report: None,
    };
    if opts.inputs_read_only {
        out.notes.push(read_only::note().to_string());
    }
    let cases: Vec<CaseSpec> = match steady(&opts) {
        Ok(ran) => {
            out.cases = ran.specs.len();
            out.runs = ran.runs;
            // A crash that the contract accepts is one here too, and the gate makes no input out
            // of a case with an accepted difference.
            let accepted = |c: &CaseSpec| accept_for(&opts, &c.name).is_some();
            ran.specs.iter().filter(|c| !accepted(c)).cloned().collect()
        }
        Err(e) => {
            let text = format!("{e:#}");
            // Anything else means that nothing could run.
            let Some(why) = text.strip_prefix(REFUSED) else {
                return Err(e);
            };
            out.problems.push(why.to_string());
            return Ok(out);
        }
    };
    if cases.is_empty() {
        out.problems.push(
            "every case has an entry in [[diff.accept]], so nothing is left to compare".to_string(),
        );
        return Ok(out);
    }
    opts.accept = Vec::new();
    opts.inputs = Vec::new();
    opts.cases = cases;
    opts.fuzz = fuzz;
    opts.runs = 1;
    opts.self_check = true;
    let report = run(&opts)?;
    let generated = report.fuzz.as_ref().map_or(0, |f| f.generated);
    out.two_ways = report.cases.iter().filter(|c| two_ways(c)).count();
    if out.two_ways > 0 {
        out.problems.push(format!(
            "the original answers {} input(s) in two ways: the gate would blame the port for it",
            out.two_ways
        ));
    }
    out.problems.extend(could_not_read(&report));
    let (problems, notes) = crashes(&report, generated, &opts);
    out.problems.extend(problems);
    out.notes.extend(notes);
    out.notes.extend(named_itself(&report));
    out.notes.extend(warned_of_itself(&report));
    if generated == 0 {
        out.problems.push(
            "no input was generated, and the gate needs some: add a file to `inputs`, or a [diff.fuzz] generator".to_string(),
        );
    }
    if report.only_exit_codes || report.nothing_compared {
        out.problems.push(
            "no case prints anything: only exit codes would be compared, and the gate fails"
                .to_string(),
        );
    }
    if report.limited > 0 {
        out.notes.push(format!(
            "{} generated input(s) take the original over its time limit: nothing is compared there. If that is the driver waiting for something, correct it",
            report.limited
        ));
    }
    if let Some(f) = report
        .fuzz
        .as_ref()
        .filter(|f| 2 * f.both_reject > generated)
    {
        out.notes.push(format!(
            "The original rejects {} of the {generated} generated inputs without printing anything on stdout, so they prove little. A [diff.fuzz] generator that writes valid inputs tests more",
            f.both_reject
        ));
    }
    out.steady = out.problems.is_empty();
    out.report = Some(report);
    Ok(out)
}

/// Both sides are the original, so this is the original disagreeing with itself. Two runs that died
/// of a signal fail too, which [`crashes`] says better.
fn two_ways(case: &CaseResult) -> bool {
    let only_died = case.crash.as_ref().is_some_and(|c| c.signal)
        && case.problems.iter().all(|p| p == BOTH_CRASHED);
    case.fails() && !only_died && !unread(case)
}

/// All that is wrong with the case is that a file it wrote can't be read: that is no change of the
/// original, and nothing was compared.
fn unread(case: &CaseResult) -> bool {
    !case.unstable
        && !case.files.is_empty()
        && case
            .files
            .iter()
            .all(|f| f.problem == FileProblem::Unreadable)
}

fn could_not_read(report: &DiffReport) -> Option<String> {
    let mut found = report.cases.iter().filter(|c| unread(c));
    let first = found.next()?;
    let times = 1 + found.count();
    let what = first.files.first().map_or("a file", |f| f.path.as_str());
    Some(format!(
        "this tool could not read `{what}` of {times} input(s), e.g. `{}`: nothing was compared there, and that says nothing of the original being steady. Make the case leave its files and folders readable (a `before` that takes the permission away cannot be compared)",
        first.input
    ))
}

/// What to say of the inputs the original dies on: problems where a port would have to die the same
/// way, and notes where only its exit status is compared.
fn crashes(
    report: &DiffReport,
    generated: usize,
    opts: &DiffOptions,
) -> (Vec<String>, Vec<String>) {
    let dead = |compared: bool| {
        report.cases.iter().filter(move |c| {
            c.crash
                .as_ref()
                .is_some_and(|crash| !crash.expected && crash.compared == compared)
        })
    };
    let count = |compared: bool| {
        let made = dead(compared).filter(|c| c.fuzz.is_some()).count();
        let cases = dead(compared).count() - made;
        format!("{cases} case(s) and {made} of the {generated} generated inputs")
    };
    // One with a command to replay it, a case of the contract first: it has a name.
    let example = |compared: bool| {
        let replayable = |c: &&CaseResult| c.crash.as_ref().is_some_and(|x| x.replay.is_some());
        let one = dead(compared).find(replayable)?;
        let crash = one.crash.as_ref()?;
        let replay = crash.replay.as_deref()?;
        let name = match one.fuzz {
            Some(_) => String::new(),
            None => format!(" (case `{}`)", one.input),
        };
        Some(format!(
            "\n      {}{name}\n      replay: {replay}",
            crash.what
        ))
    };
    let (mut problems, mut notes) = (Vec::new(), Vec::new());
    if let Some(example) = example(true) {
        let signal = |c: &CaseResult| c.crash.as_ref().is_some_and(|x| x.signal);
        let ways_out = if dead(true).any(signal) {
            // An accepted difference is of a case: it says nothing of a generated input.
            let case = if dead(true).any(|c| signal(c) && c.fuzz.is_none()) {
                " For a case of the contract, a signal can also be accepted: an [[diff.accept]] entry with the `difference` a port's run gives"
            } else {
                ""
            };
            format!(
                "Make the driver answer to any input: a port cannot be asked to die of a signal.{case}"
            )
        } else {
            "Make the driver answer to any input: catch the error, print one line and exit with a status. If this is how the original answers, and the port is to print what is compared here, say so in riir.toml: `expected_crashes = [\"<text of that stderr>\"]` under [diff], which changes nothing that is compared. If the port only needs the same exit status and stdout: `stderr = \"warn\"`".to_string()
        };
        problems.push(format!(
            "the original dies on {}, and the gate would ask the port to die the same way:{example}\n      {ways_out}",
            count(true)
        ));
    }
    let expected = report
        .cases
        .iter()
        .filter(|c| c.crash.as_ref().is_some_and(|x| x.expected))
        .count();
    if expected > 0 {
        notes.push(format!(
            "{expected} input(s) end as `expected_crashes` says the original answers"
        ));
    }
    if let Some(example) = example(false).filter(|_| !opts.ignore_stderr) {
        // Under `strict` it is the rules that take the trace out, and what they leave counts.
        let asked = if opts.compare_stderr {
            "A rule of the contract takes the trace out of the stderr that is compared, so a port needs the same exit status, stdout and what the rules leave of stderr"
        } else {
            "Its stderr is not compared, so a port only needs the same exit status and stdout"
        };
        notes.push(format!(
            "the original dies on {}. {asked}:{example}",
            count(false)
        ));
    }
    (problems, notes)
}

/// The original's interpreter warns, and names the file it warns about by where this machine has it.
fn warned_of_itself(report: &DiffReport) -> Option<String> {
    let mut found = report.cases.iter().filter_map(|c| c.warned.as_deref());
    let path = found.next()?;
    let times = 1 + found.count();
    let file = regex::escape(path.rsplit('/').next().unwrap_or(path));
    Some(format!(
        "a warning of the original's interpreter names its file `{path}` in {times} output(s). A port cannot print that path: keep \
         what has to match, the warning, with [[diff.replace]] `pattern = '\\S+/{file}:\\d+: (\\w*Warning: [^\\n]*)\\n([ \\t][^\\n]*\\n)?'` and \
         `with = \"$1\\n\"` before the pin"
    ))
}

/// The original writes its own path, which a port must not carry: the rule that maps both names has
/// to be pinned with the cases.
fn named_itself(report: &DiffReport) -> Option<String> {
    let found: Vec<(&CaseResult, &str)> = report
        .cases
        .iter()
        .filter_map(|c| Some((c, c.own_path.as_deref()?)))
        .collect();
    // A case of the contract first: it has a name to look for.
    let (first, path) = *found
        .iter()
        .find(|(c, _)| c.fuzz.is_none())
        .or(found.first())?;
    let first = match first.fuzz {
        Some(_) => "a generated input".to_string(),
        None => format!("case `{}`", first.input),
    };
    let times = found.len();
    let pattern = regex::escape(path);
    Some(format!(
        "the original prints its own path `{path}` in {times} output(s), such as that of {first}. A port that carries it fails the audit: let it print its own name, \
         and map both before the pin, with [[diff.replace]] `pattern = '{pattern}|<the port's name>'` and `with = \"PROG\"`"
    ))
}
