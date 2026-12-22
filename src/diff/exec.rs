//! Running the two programs: shell, input, timeout, captured output.

use super::compare::changed_between_runs;
use super::suggest::{self, Mask};
use super::time::{Limit, Limits};
use super::{CaseSpec, DiffOptions, env};
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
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
}

/// True if a `{}` sits inside shell quotes. The substitution is already quoted, so quoting it again
/// would either pass the literal text or split the path into words.
pub(super) fn quoted_placeholder(template: &str) -> bool {
    let mut quote = None;
    let mut chars = template.chars().peekable();
    while let Some(c) = chars.next() {
        match (quote, c) {
            (None, '\\') | (Some('"'), '\\') => {
                chars.next();
            }
            (None, '\'' | '"') => quote = Some(c),
            (Some(q), c) if c == q => quote = None,
            (Some(_), '{') if chars.peek() == Some(&'}') => return true,
            _ => {}
        }
    }
    false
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
    command.args(["-c", &line.replace("{}", "\"$RIIR_INPUT\"")]);
    command
}

/// `Command::args` would escape the quotes as `\"`, which cmd does not understand: the program would
/// get a path with quotes in it. `/S` makes cmd drop the outer pair and keep the rest as written.
#[cfg(windows)]
pub(super) fn shell(line: &str) -> Command {
    let line = line.replace("{}", "\"%RIIR_INPUT%\"");
    let mut command = Command::new("cmd");
    std::os::windows::process::CommandExt::raw_arg(&mut command, format!("/D /S /C \"{line}\""));
    command
}

pub(super) fn shell_command(line: &str, case: &CaseSpec, opts: &DiffOptions) -> Command {
    let mut command = shell(line);
    env::apply(&mut command, case, opts);
    if let Some(dir) = &opts.dir {
        command.current_dir(dir);
    }
    // A group of its own, so a timeout can kill grandchildren too.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command
}

pub(super) fn kill_tree(child: &mut Child) {
    let pid = child.id();
    let mut killer = if cfg!(windows) {
        let mut c = Command::new("taskkill");
        c.args(["/F", "/T", "/PID", &pid.to_string()]);
        c
    } else {
        let mut c = Command::new("kill");
        c.args(["-KILL", "--", &format!("-{pid}")]);
        c
    };
    let _ = killer
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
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
    let failed = |e: String| RunOutput {
        stdout: Vec::new(),
        stderr: Vec::new(),
        code: None,
        signal: None,
        truncated: false,
        timed_out: None,
        elapsed: start.elapsed(),
        spawn_error: Some(e),
    };
    // Read it first: an unreadable input piped as nothing would make both sides agree on nothing.
    let stdin_data = match &stdin_from {
        Some(path) => match std::fs::read(at(dir, path)) {
            Ok(data) => Some(data),
            Err(e) => return failed(format!("cannot read {}: {e}", path.display())),
        },
        None => None,
    };
    let mut command = shell_command(&line, case, opts);
    command
        .stdin(if stdin_data.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let timeout = limit.time;
    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(e) => return failed(e.to_string()),
    };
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
    let (code, signal) = status.map_or((None, None), exit);
    RunOutput {
        stdout,
        stderr,
        code,
        signal,
        truncated: out_cut || err_cut,
        timed_out,
        elapsed,
        spawn_error: None,
    }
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
pub(super) struct CaseRun {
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
}

/// Run both programs on a case, `runs` times when the first one completes. `index` decides who
/// goes first: whoever goes second finds warmer caches, so they take turns. With a `timeout_factor`
/// the original starts, because its time sets the limit of the port.
pub(super) fn run_case(case: &CaseSpec, index: usize, runs: usize, opts: &DiffOptions) -> CaseRun {
    let mut limits = Limits::new(case, opts);
    let new_starts = index % 2 == 1 && limits.factor.is_none();
    let mut pair = |new_first: bool| {
        let early = new_first.then(|| run_one(&opts.new, case, limits.port(), opts));
        let old = run_one(&opts.old, case, limits.original(), opts);
        limits.original_took(old.elapsed);
        let new = early.unwrap_or_else(|| run_one(&opts.new, case, limits.port(), opts));
        (old, new)
    };
    let (old, new) = pair(new_starts);
    let complete = [("old", &old), ("new", &new)]
        .iter()
        .all(|(who, r)| broken(who, r).is_none() && r.signal.is_none());
    let mut times = vec![(old.elapsed, new.elapsed)];
    // The first run that disagrees with run 1.
    let mut changes: [Option<String>; 2] = [None, None];
    let mut masks = Vec::new();
    if complete {
        for round in 1..runs {
            let (o, n) = pair((index + round) % 2 == 1);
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
            if o.timed_out.is_some() || n.timed_out.is_some() {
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
    }
}
