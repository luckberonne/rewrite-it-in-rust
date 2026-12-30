//! Running the two programs: shell, input, timeout, captured output.

use super::compare::changed_between_runs;
use super::files::{Files, OUT, Place};
use super::fresh;
use super::input::Original;
use super::process::{group_is_alive, kill_tree};
use super::recorded::Recording;
use super::suggest::{self, Mask};
use super::time::{Limit, Limits};
use super::tree::Tree;
use super::{CaseSpec, DiffOptions, env};
use std::collections::BTreeSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

/// Captured bytes per stream. Anything longer fails the case instead of exhausting memory.
pub(super) const MAX_OUTPUT: usize = 16 * 1024 * 1024;

pub(super) struct RunOutput {
    pub(super) stdout: Vec<u8>,
    pub(super) stderr: Vec<u8>,
    pub(super) code: Option<i32>,
    pub(super) signal: Option<i32>,
    pub(super) truncated: bool,
    /// The limit it went over.
    pub(super) timed_out: Option<Limit>,
    pub(super) elapsed: Duration,
    pub(super) spawn_error: Option<String>,
    /// It left a process behind that was still running at the timeout.
    pub(super) lingers: Option<Limit>,
    /// What it wrote in the places under comparison.
    pub(super) files: Tree,
    /// The forms in which its outputs wrote the path of `{out}`.
    pub(super) spelled: BTreeSet<usize>,
    /// The output is that of several steps, each after a line of ours (see `steps`).
    pub(super) stepped: bool,
}

impl RunOutput {
    /// The program never ran.
    pub(super) fn failed(error: String) -> Self {
        RunOutput {
            stdout: Vec::new(),
            stderr: Vec::new(),
            code: None,
            signal: None,
            truncated: false,
            timed_out: None,
            elapsed: Duration::ZERO,
            spawn_error: Some(error),
            lingers: None,
            files: Tree::default(),
            spelled: BTreeSet::new(),
            stepped: false,
        }
    }

    /// What the program printed to stdout: without the lines that say which step is which.
    pub(super) fn printed(&self) -> std::borrow::Cow<'_, [u8]> {
        super::steps::printed(&self.stdout, self.stepped)
    }

    /// The same for stderr.
    pub(super) fn printed_err(&self) -> std::borrow::Cow<'_, [u8]> {
        super::steps::printed(&self.stderr, self.stepped)
    }

    /// Write `{out}` in the outputs instead of its path.
    pub(super) fn spell(&mut self, opts: &DiffOptions) {
        let mut seen = BTreeSet::new();
        self.stdout = self
            .files
            .spelling
            .apply(&self.stdout, &mut seen)
            .into_owned();
        // Stderr shows up in the report even when it is not compared.
        let mut in_stderr = BTreeSet::new();
        self.stderr = self
            .files
            .spelling
            .apply(&self.stderr, &mut in_stderr)
            .into_owned();
        if opts.compare_stderr {
            seen.extend(in_stderr);
        }
        self.spelled = seen;
    }
}

/// The placeholder that sits inside shell quotes, if one does. The substitution is already quoted,
/// so quoting it again would either pass the literal text or split the path into words.
pub(super) fn quoted_placeholder(template: &str) -> Option<&'static str> {
    let mut quote = None;
    let mut chars = template.char_indices();
    while let Some((i, c)) = chars.next() {
        match (quote, c) {
            (None, '\\') | (Some('"'), '\\') => {
                chars.next();
            }
            (None, '\'' | '"') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (Some(_), '{') => {
                let found = ["{}", OUT]
                    .into_iter()
                    .find(|p| template[i..].starts_with(p));
                if found.is_some() {
                    return found;
                }
            }
            _ => {}
        }
    }
    None
}

/// `path` as seen from where the commands run.
pub(super) fn at(dir: Option<&Path>, path: &Path) -> PathBuf {
    dir.map_or_else(|| path.to_path_buf(), |d| d.join(path))
}

/// The shell line for one case. A case without an input drops `{}`; `args` go at the end.
pub(super) fn command_line(template: &str, case: &CaseSpec) -> String {
    let base = if case.input.is_some() {
        template.to_string()
    } else {
        template.replace("{}", "")
    };
    if case.args.is_empty() {
        base
    } else {
        format!("{} {}", base.trim_end(), case.args)
    }
}

#[cfg(not(windows))]
pub(super) fn shell(line: &str) -> Command {
    let mut command = Command::new("sh");
    let line = line
        .replace("{}", "\"$RIIR_INPUT\"")
        .replace(OUT, "\"$RIIR_OUT\"");
    command.args(["-c", &line]);
    command
}

/// `Command::args` would escape the quotes as `\"`, which cmd does not understand: the program would
/// get a path with quotes in it. `/S` makes cmd drop the outer pair and keep the rest as written.
#[cfg(windows)]
pub(super) fn shell(line: &str) -> Command {
    // `{out}/a.txt` works in the contract of every system, but cmd reads `/a` as an option.
    let line = line
        .replace("{}", "\"%RIIR_INPUT%\"")
        .replace("{out}/", "{out}\\")
        .replace(OUT, "\"%RIIR_OUT%\"");
    let mut command = Command::new("cmd");
    std::os::windows::process::CommandExt::raw_arg(&mut command, format!("/D /S /C \"{line}\""));
    command
}

fn shell_command(line: &str, case: &CaseSpec, opts: &DiffOptions, place: &Place) -> Command {
    let line = match &place.root {
        Some(_) => line.replace(fresh::ROOT, fresh::ROOT_VAR),
        None => line.to_string(),
    };
    let mut command = shell(&line);
    env::apply(&mut command, case, opts, place);
    if let Some(dir) = place.cwd.as_ref().or(opts.dir.as_ref()) {
        command.current_dir(dir);
    }
    // A group of its own, so a timeout can kill grandchildren too.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command
}

/// Drain a pipe on its own thread, keeping at most `MAX_OUTPUT` bytes.
pub(super) fn capture(pipe: Option<impl Read + Send + 'static>) -> Receiver<(Vec<u8>, bool)> {
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        let mut buf = Vec::new();
        let mut truncated = false;
        if let Some(mut p) = pipe {
            let mut chunk = [0u8; 64 * 1024];
            while let Ok(n) = p.read(&mut chunk) {
                if n == 0 {
                    break;
                }
                let keep = n.min(MAX_OUTPUT - buf.len());
                buf.extend_from_slice(&chunk[..keep]);
                truncated |= keep < n;
            }
        }
        let _ = tx.send((buf, truncated));
    });
    rx
}

/// The exit code, or the signal that ended the program. A shell that waits for a program that
/// crashes (`cd x && ./tool`, on some shells) exits with 128 plus the signal; that is a crash too,
/// or the same contract would mean something else with another `sh`.
#[cfg(unix)]
pub(super) fn exit(status: ExitStatus) -> (Option<i32>, Option<i32>) {
    // SIGILL, SIGABRT, SIGBUS on Linux and on macOS, SIGFPE and SIGSEGV: what a program does to
    // itself. Not SIGKILL or SIGTERM, which others send.
    const CRASHES: [i32; 6] = [4, 6, 7, 10, 8, 11];
    match status.code() {
        Some(code) if CRASHES.contains(&(code - 128)) => (None, Some(code - 128)),
        code => (code, std::os::unix::process::ExitStatusExt::signal(&status)),
    }
}

/// Windows has no signals: a crash is an exit code from `0xC0000000` (an access violation is
/// `0xC0000005`), which is what we call the signal.
#[cfg(not(unix))]
pub(super) fn exit(status: ExitStatus) -> (Option<i32>, Option<i32>) {
    match status.code() {
        Some(code) if (-0x4000_0000..-0x3000_0000).contains(&code) => (None, Some(code)),
        code => (code, None),
    }
}

pub(super) fn run_one(
    template: &str,
    case: &CaseSpec,
    limit: Limit,
    opts: &DiffOptions,
    place: &Place,
) -> RunOutput {
    let dir = opts.dir.as_deref();
    let line = command_line(template, case);
    let stdin_from = case.stdin.clone().or_else(|| {
        if line.contains("{}") {
            None
        } else {
            case.input.clone()
        }
    });
    let start = Instant::now();
    // Read it first: an unreadable input piped as nothing would make both sides agree on nothing.
    let stdin_data = match &stdin_from {
        Some(path) => match std::fs::read(at(dir, path)) {
            Ok(data) => Some(data),
            Err(e) => return RunOutput::failed(format!("cannot read {}: {e}", path.display())),
        },
        None => None,
    };
    let mut command = shell_command(&line, case, opts, place);
    command
        .stdin(if stdin_data.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(match opts.stdout.map(super::Broken::stdout) {
            None => Stdio::piped(),
            Some(Ok(broken)) => broken,
            Some(Err(e)) => return RunOutput::failed(format!("cannot break the output: {e}")),
        })
        .stderr(Stdio::piped());

    let timeout = limit.time;
    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(e) => return RunOutput::failed(e.to_string()),
    };
    // Ended with the run, also if we are interrupted.
    let _listed = super::reaper::group(child.id());
    if let (Some(data), Some(mut stdin)) = (stdin_data, child.stdin.take()) {
        thread::spawn(move || {
            let _ = stdin.write_all(&data);
        });
    }
    let out_rx = capture(child.stdout.take());
    let err_rx = capture(child.stderr.take());

    let mut timed_out = None;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if start.elapsed() > timeout => {
                kill_tree(&mut child);
                timed_out = Some(limit);
                break child.wait().ok();
            }
            Ok(None) => thread::sleep(Duration::from_millis(2)),
            Err(_) => break None,
        }
    };
    let elapsed = start.elapsed();
    // A background process can keep the pipes open after the shell has exited.
    let mut collect = |rx: Receiver<(Vec<u8>, bool)>| {
        rx.recv_timeout(timeout.saturating_sub(start.elapsed()))
            .or_else(|_| {
                timed_out = Some(limit);
                kill_tree(&mut child);
                rx.recv_timeout(Duration::from_secs(1))
            })
            .unwrap_or_default()
    };
    let (stdout, out_cut) = collect(out_rx);
    let (stderr, err_cut) = collect(err_rx);
    // Its files are final when nobody is left to write them.
    let mut lingers = None;
    if place.collects && timed_out.is_none() {
        while group_is_alive(child.id()) && start.elapsed() < timeout {
            thread::sleep(Duration::from_millis(5));
        }
        if group_is_alive(child.id()) {
            kill_tree(&mut child);
            lingers = Some(limit);
        }
    }
    let (code, signal) = status.map_or((None, None), exit);
    #[cfg(windows)]
    let code = match code {
        // As a batch file has it, and as `sh` says 127.
        Some(1) if stdout.is_empty() && cmd_has_no_program(&command, &line, place) => Some(9009),
        code => code,
    };
    RunOutput {
        stdout,
        stderr,
        code,
        signal,
        truncated: out_cut || err_cut,
        timed_out,
        elapsed,
        spawn_error: None,
        lingers,
        files: Tree::default(),
        spelled: BTreeSet::new(),
        stepped: false,
    }
}

#[cfg(windows)]
fn cmd_has_no_program(command: &Command, line: &str, place: &Place) -> bool {
    // What the command was given, or else what it inherits.
    let var = |name: &str| {
        command
            .get_envs()
            .find(|(key, _)| key.eq_ignore_ascii_case(name))
            .map_or_else(
                || std::env::var_os(name),
                |(_, value)| value.map(std::ffi::OsStr::to_os_string),
            )
    };
    let cwd = command.get_current_dir().unwrap_or(Path::new("."));
    let line = match &place.root {
        Some(root) => line.replace(fresh::ROOT, &root.to_string_lossy()),
        None => line.to_string(),
    };
    let extensions = var("PATHEXT").map_or_else(
        || ".COM;.EXE;.BAT;.CMD".to_string(),
        |e| e.to_string_lossy().into_owned(),
    );
    super::not_there::not_there(&line, cwd, var("PATH").as_deref(), &extensions)
}

pub(super) fn exit_name(r: &RunOutput) -> String {
    match (r.code, r.signal) {
        (Some(c), _) => c.to_string(),
        (None, Some(s)) if s < 0 => format!("{s:#010X}"),
        (None, Some(s)) => format!("signal {s}"),
        _ => "unknown".to_string(),
    }
}

/// Reasons a case fails no matter what the other side printed.
pub(super) fn broken(who: &str, r: &RunOutput) -> Option<String> {
    if let Some(e) = &r.spawn_error {
        Some(format!("{who} failed to start: {e}"))
    } else if let Some(limit) = r.timed_out {
        Some(format!("{who} timed out after {limit}"))
    } else if let Some(limit) = r.lingers {
        Some(format!(
            "{who} left a process running {limit} after it started, so its files may not be final"
        ))
    } else if let Some(why) = crate::http::why_nothing(r.code, &r.stderr) {
        Some(format!("{who} gave nothing to compare: {why}"))
    } else if matches!(r.code, Some(126 | 127 | 9009)) {
        Some(format!(
            "{who} command not found or not executable (exit {})",
            exit_name(r)
        ))
    } else if r.truncated {
        Some(format!("{who} printed more than {} MiB", MAX_OUTPUT >> 20))
    } else {
        None
    }
}

/// What happened when a case ran.
pub(crate) struct CaseRun {
    /// The first run of each program: the ones that get compared.
    pub(super) old: RunOutput,
    pub(super) new: RunOutput,
    /// (old, new) wall time of each run.
    pub(super) times: Vec<(Duration, Duration)>,
    /// Both programs ran to completion, so the times count.
    pub(super) complete: bool,
    /// How each program changed its answer in a later run, at most one entry per program.
    pub(super) changes: Vec<String>,
    /// What would hide those changes, when they are of a known kind.
    pub(super) masks: Vec<Mask>,
    /// The arguments of the case's steps, to name the one that differs.
    pub(super) steps: Vec<String>,
}

impl CaseRun {
    /// It has what a loaded machine causes: a timeout, a program that could not start or was
    /// killed, or an answer that changed between runs. Before it counts, it runs again alone.
    pub(super) fn doubtful(&self) -> bool {
        let strained = |r: &RunOutput| {
            r.timed_out.is_some()
                || r.lingers.is_some()
                || r.spawn_error.is_some()
                || r.signal == Some(9)
        };
        strained(&self.old) || strained(&self.new) || !self.changes.is_empty()
    }
}

/// Run both programs on a case, `runs` times when the first one completes. `index` decides who
/// goes first: whoever goes second finds warmer caches, so they take turns. With a `timeout_factor`
/// the original starts, because its time sets the limit of the port. With a `recording`, only the
/// port runs.
pub(super) fn run_case(
    case: &CaseSpec,
    index: usize,
    runs: usize,
    opts: &DiffOptions,
    files: &Files<'_>,
    recording: Option<&Recording>,
) -> CaseRun {
    // An input that can't be read is reported by the program, or by `run_one`.
    let original = case
        .input
        .as_ref()
        .and_then(|input| Original::read(input, at(opts.dir.as_deref(), input)).ok());
    let original = original.as_ref();
    let _protected = original.and_then(Original::protect);
    let mut limits = Limits::new(case, opts);
    let mut pair = |round: usize| {
        let old = |limit| match recording {
            Some(recording) => recording.play(case, original),
            None => files.run(
                &format!("old-{round}"),
                &opts.old,
                case,
                index,
                limit,
                original,
            ),
        };
        let new = |limit| {
            files.run(
                &format!("new-{round}"),
                &opts.new,
                case,
                index,
                limit,
                original,
            )
        };
        let new_first = (index + round) % 2 == 1 && (round > 0 || limits.factor.is_none());
        let early = new_first.then(|| new(limits.port()));
        let old = old(limits.original());
        limits.original_took(old.elapsed);
        let new = early.unwrap_or_else(|| new(limits.port()));
        (old, new)
    };
    let (old, new) = pair(0);
    let complete = [("old", &old), ("new", &new)]
        .iter()
        .all(|(who, r)| broken(who, r).is_none() && r.signal.is_none());
    let mut times = vec![(old.elapsed, new.elapsed)];
    // The first run that disagrees with run 1.
    let mut changes: [Option<String>; 2] = [None, None];
    let mut masks = Vec::new();
    if complete {
        for round in 1..runs {
            let (o, n) = pair(round);
            for (change, (who, first, again)) in changes
                .iter_mut()
                .zip([("old", &old, &o), ("new", &new, &n)])
            {
                if change.is_none() {
                    *change = changed_between_runs(who, first, again, round + 1, opts);
                    if change.is_some() {
                        let mut found = suggest::masks(&case.name, first, again, opts);
                        // The original sets the format. A mask that only covers what the port
                        // prints would hide that it prints something else.
                        found.retain(|m| who == "old" || m.covers(&old, opts));
                        masks.extend(found);
                    }
                }
            }
            let ended = |r: &RunOutput| r.timed_out.is_none() && r.lingers.is_none();
            if !ended(&o) || !ended(&n) {
                break;
            }
            times.push((o.elapsed, n.elapsed));
        }
    }
    CaseRun {
        old,
        new,
        times,
        complete,
        changes: changes.into_iter().flatten().collect(),
        masks,
        steps: case.steps.clone(),
    }
}
