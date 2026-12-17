//! `cargo riir diff`: differential testing. Run the old and the new program on
//! the same inputs and compare exit codes, stdout and (optionally) stderr.

use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

#[derive(Debug, Clone)]
pub struct DiffOptions {
    /// Command for the original program. `{}` is replaced by the input path; without `{}` the input is piped to stdin.
    pub old: String,
    pub new: String,
    pub inputs: Vec<PathBuf>,
    pub compare_stderr: bool,
    pub ignore_trailing_whitespace: bool,
    pub timeout: Duration,
    /// Times each side runs on each input when measuring speed. Outputs come from the first.
    pub runs: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Speed {
    Faster,
    Slower,
    /// The difference is no bigger than the noise, or there was only one run.
    Inconclusive,
}

#[derive(Debug, Clone, Serialize)]
pub struct FirstDiff {
    pub stream: String,
    pub line: usize,
    pub old: String,
    pub new: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct CaseResult {
    pub input: String,
    pub ok: bool,
    pub problems: Vec<String>,
    pub first_diff: Option<FirstDiff>,
    pub old_ms: f64,
    pub new_ms: f64,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiffReport {
    pub total: usize,
    pub matched: usize,
    pub failed: usize,
    pub old_total_ms: f64,
    pub new_total_ms: f64,
    /// old / new wall time. > 1 means the new program is faster.
    pub speedup: Option<f64>,
    pub speed: Option<Speed>,
    pub runs: usize,
    pub cases: Vec<CaseResult>,
}

/// Captured bytes per stream. Anything longer fails the case instead of exhausting memory.
const MAX_OUTPUT: usize = 16 * 1024 * 1024;

struct RunOutput {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    code: Option<i32>,
    signal: Option<i32>,
    truncated: bool,
    timed_out: bool,
    elapsed: Duration,
    spawn_error: Option<String>,
}

/// Every regular file under the given paths, sorted, hidden files skipped.
pub fn collect_inputs(paths: &[PathBuf]) -> Result<Vec<PathBuf>> {
    fn walk(dir: &Path, out: &mut Vec<PathBuf>) -> Result<()> {
        let mut entries: Vec<_> = std::fs::read_dir(dir)
            .with_context(|| format!("cannot read {}", dir.display()))?
            .flatten()
            .collect();
        entries.sort_by_key(|e| e.path());
        for e in entries {
            let p = e.path();
            if e.file_name().to_string_lossy().starts_with('.') {
                continue;
            }
            if p.is_dir() {
                walk(&p, out)?;
            } else if p.is_file() {
                out.push(p);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    for p in paths {
        if p.is_dir() {
            walk(p, &mut out)?;
        } else if p.is_file() {
            out.push(p.clone());
        } else {
            bail!("input not found: {}", p.display());
        }
    }
    if out.is_empty() {
        bail!("no input files found");
    }
    Ok(out)
}

/// True if a `{}` sits inside shell quotes. The substitution is already quoted, so quoting it again
/// would either pass the literal text or split the path into words.
fn quoted_placeholder(template: &str) -> bool {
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

/// The path travels in an environment variable, so a hostile file name is never parsed by the shell.
fn shell_command(template: &str, input: &Path) -> Command {
    let mut command = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", &template.replace("{}", "\"%RIIR_INPUT%\"")]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", &template.replace("{}", "\"$RIIR_INPUT\"")]);
        c
    };
    command.env("RIIR_INPUT", input);
    // A group of its own, so a timeout can kill grandchildren too.
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(&mut command, 0);
    command
}

fn kill_tree(child: &mut Child) {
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
fn capture(pipe: Option<impl Read + Send + 'static>) -> Receiver<(Vec<u8>, bool)> {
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

fn exit_signal(status: &ExitStatus) -> Option<i32> {
    #[cfg(unix)]
    return std::os::unix::process::ExitStatusExt::signal(status);
    #[cfg(not(unix))]
    {
        let _ = status;
        None
    }
}

fn run_one(template: &str, input: &Path, timeout: Duration) -> RunOutput {
    let use_stdin = !template.contains("{}");
    let mut command = shell_command(template, input);
    command
        .stdin(if use_stdin {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let start = Instant::now();
    let mut child = match command.spawn() {
        Ok(c) => c,
        Err(e) => {
            return RunOutput {
                stdout: Vec::new(),
                stderr: Vec::new(),
                code: None,
                signal: None,
                truncated: false,
                timed_out: false,
                elapsed: start.elapsed(),
                spawn_error: Some(e.to_string()),
            };
        }
    };
    if use_stdin && let Some(mut stdin) = child.stdin.take() {
        let data = std::fs::read(input).unwrap_or_default();
        thread::spawn(move || {
            let _ = stdin.write_all(&data);
        });
    }
    let out_rx = capture(child.stdout.take());
    let err_rx = capture(child.stderr.take());

    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if start.elapsed() > timeout => {
                kill_tree(&mut child);
                timed_out = true;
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
                timed_out = true;
                kill_tree(&mut child);
                rx.recv_timeout(Duration::from_secs(1))
            })
            .unwrap_or_default()
    };
    let (stdout, out_cut) = collect(out_rx);
    let (stderr, err_cut) = collect(err_rx);
    RunOutput {
        stdout,
        stderr,
        code: status.and_then(|s| s.code()),
        signal: status.as_ref().and_then(exit_signal),
        truncated: out_cut || err_cut,
        timed_out,
        elapsed,
        spawn_error: None,
    }
}

/// Lines as raw bytes: lossy UTF-8 decoding would make different invalid bytes look equal.
fn normalize(bytes: &[u8], trim: bool) -> Vec<Vec<u8>> {
    let mut lines: Vec<Vec<u8>> = bytes
        .split(|b| *b == b'\n')
        .map(|l| {
            if trim {
                l.trim_ascii_end().to_vec()
            } else {
                l.to_vec()
            }
        })
        .collect();
    if trim {
        while lines.last().is_some_and(Vec::is_empty) {
            lines.pop();
        }
    }
    lines
}

fn show_line(line: Option<&Vec<u8>>) -> String {
    match line {
        None => "<end of output>".to_string(),
        Some(l) => match std::str::from_utf8(l) {
            Ok(s) => clip(s),
            Err(_) => clip(&l.escape_ascii().to_string()),
        },
    }
}

fn exit_name(r: &RunOutput) -> String {
    match (r.code, r.signal) {
        (Some(c), _) => c.to_string(),
        (None, Some(s)) => format!("signal {s}"),
        _ => "unknown".to_string(),
    }
}

/// Reasons a case fails no matter what the other side printed.
fn broken(who: &str, r: &RunOutput, timeout: Duration) -> Option<String> {
    if let Some(e) = &r.spawn_error {
        Some(format!("{who} failed to start: {e}"))
    } else if r.timed_out {
        Some(format!(
            "{who} timed out after {:.1}s",
            timeout.as_secs_f64()
        ))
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

fn clip(s: &str) -> String {
    const MAX: usize = 160;
    if s.chars().count() > MAX {
        format!("{}…", s.chars().take(MAX).collect::<String>())
    } else {
        s.to_string()
    }
}

fn first_diff(stream: &str, old: &[Vec<u8>], new: &[Vec<u8>]) -> Option<FirstDiff> {
    let n = old.len().max(new.len());
    (0..n).find_map(|i| {
        let (a, b) = (old.get(i), new.get(i));
        (a != b).then(|| FirstDiff {
            stream: stream.to_string(),
            line: i + 1,
            old: show_line(a),
            new: show_line(b),
        })
    })
}

fn median(mut v: Vec<Duration>) -> Duration {
    v.sort_unstable();
    let mid = v.len() / 2;
    match v.len() % 2 {
        0 if mid > 0 => (v[mid - 1] + v[mid]) / 2,
        _ => v.get(mid).copied().unwrap_or_default(),
    }
}

/// A claim needs every round to agree by more than this, and at least a millisecond per input.
const NOISE_RATIO: f64 = 1.1;
const NOISE_PER_CASE: Duration = Duration::from_millis(1);

/// `rounds` holds the total (old, new) time of each repetition over all inputs.
fn judge(rounds: &[(Duration, Duration)], inputs: usize) -> Speed {
    let enough = NOISE_PER_CASE * inputs as u32;
    let beats = |fast: Duration, slow: Duration| {
        slow.as_secs_f64() > fast.as_secs_f64() * NOISE_RATIO && slow - fast > enough
    };
    if rounds.len() < 2 {
        Speed::Inconclusive
    } else if rounds.iter().all(|&(old, new)| beats(new, old)) {
        Speed::Faster
    } else if rounds.iter().all(|&(old, new)| beats(old, new)) {
        Speed::Slower
    } else {
        Speed::Inconclusive
    }
}

pub fn run(opts: &DiffOptions) -> Result<DiffReport> {
    if quoted_placeholder(&opts.old) || quoted_placeholder(&opts.new) {
        bail!("don't put quotes around {{}}: the input path is already passed safely quoted");
    }
    let inputs = collect_inputs(&opts.inputs)?;
    let mut cases = Vec::with_capacity(inputs.len());
    let (mut old_total, mut new_total) = (Duration::ZERO, Duration::ZERO);
    let runs = opts.runs.max(1);
    let mut rounds = vec![(Duration::ZERO, Duration::ZERO); runs];
    let mut timed = 0;

    for (index, input) in inputs.iter().enumerate() {
        // Whoever goes second finds warmer caches, so take turns.
        let pair = |new_first: bool| {
            if new_first {
                let new = run_one(&opts.new, input, opts.timeout);
                (run_one(&opts.old, input, opts.timeout), new)
            } else {
                let old = run_one(&opts.old, input, opts.timeout);
                (old, run_one(&opts.new, input, opts.timeout))
            }
        };
        let (old, new) = pair(index % 2 == 1);
        // Time only inputs where both programs ran to completion.
        let complete = [("old", &old), ("new", &new)]
            .iter()
            .all(|(who, r)| broken(who, r, opts.timeout).is_none() && r.signal.is_none());
        let mut times = vec![(old.elapsed, new.elapsed)];
        if complete {
            for round in 1..runs {
                let (o, n) = pair((index + round) % 2 == 1);
                if o.timed_out || n.timed_out {
                    break;
                }
                times.push((o.elapsed, n.elapsed));
            }
        }
        let old_time = median(times.iter().map(|t| t.0).collect());
        let new_time = median(times.iter().map(|t| t.1).collect());
        if complete {
            timed += 1;
            old_total += old_time;
            new_total += new_time;
            rounds.truncate(times.len());
            for (total, t) in rounds.iter_mut().zip(&times) {
                total.0 += t.0;
                total.1 += t.1;
            }
        }

        let mut problems = Vec::new();
        let mut diff = None;
        for (who, r) in [("old", &old), ("new", &new)] {
            problems.extend(broken(who, r, opts.timeout));
        }
        if problems.is_empty() {
            if old.signal.is_some() && new.signal.is_some() {
                problems.push("both programs crashed".to_string());
            }
            if (old.code, old.signal) != (new.code, new.signal) {
                problems.push(format!(
                    "exit status differs: old {}, new {}",
                    exit_name(&old),
                    exit_name(&new)
                ));
            }
            let trim = opts.ignore_trailing_whitespace;
            let (so, sn) = (normalize(&old.stdout, trim), normalize(&new.stdout, trim));
            if so != sn {
                let d = first_diff("stdout", &so, &sn);
                problems.push(format!(
                    "stdout differs at line {}",
                    d.as_ref().map_or(0, |d| d.line)
                ));
                diff = d;
            }
            if opts.compare_stderr {
                let (eo, en) = (normalize(&old.stderr, trim), normalize(&new.stderr, trim));
                if eo != en {
                    let d = first_diff("stderr", &eo, &en);
                    problems.push(format!(
                        "stderr differs at line {}",
                        d.as_ref().map_or(0, |d| d.line)
                    ));
                    if diff.is_none() {
                        diff = d;
                    }
                }
            }
        }
        cases.push(CaseResult {
            input: input.display().to_string(),
            ok: problems.is_empty(),
            problems,
            first_diff: diff,
            old_ms: old_time.as_secs_f64() * 1000.0,
            new_ms: new_time.as_secs_f64() * 1000.0,
        });
    }

    let matched = cases.iter().filter(|c| c.ok).count();
    let new_ms = new_total.as_secs_f64() * 1000.0;
    Ok(DiffReport {
        total: cases.len(),
        matched,
        failed: cases.len() - matched,
        old_total_ms: old_total.as_secs_f64() * 1000.0,
        new_total_ms: new_ms,
        // Speed means nothing if not a single output matches.
        speedup: (matched > 0 && new_ms > 0.0).then(|| old_total.as_secs_f64() * 1000.0 / new_ms),
        speed: (matched > 0 && new_ms > 0.0).then(|| judge(&rounds, timed)),
        runs: rounds.len(),
        cases,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_first_difference() {
        let a = vec![b"x".to_vec(), b"y".to_vec()];
        let b = vec![b"x".to_vec()];
        let d = first_diff("stdout", &a, &b).unwrap();
        assert_eq!(d.line, 2);
        assert_eq!(d.new, "<end of output>");
        assert!(first_diff("stdout", &a, &a).is_none());
    }

    #[test]
    fn trims_trailing_whitespace_when_asked() {
        assert_eq!(
            normalize(b"a  \r\nb\n\n", true),
            vec![b"a".to_vec(), b"b".to_vec()]
        );
        assert_eq!(normalize(b"a\n", false), vec![b"a".to_vec(), Vec::new()]);
    }

    #[cfg(unix)]
    #[test]
    fn detects_matches_and_mismatches() {
        let dir = std::env::temp_dir().join(format!("riir-diff-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("a.txt"), "hello\n").unwrap();
        std::fs::write(dir.join("b.txt"), "HELLO\n").unwrap();
        let opts = DiffOptions {
            old: "cat".into(),
            new: "tr 'A-Z' 'a-z' < {}".into(),
            inputs: vec![dir.clone()],
            compare_stderr: true,
            ignore_trailing_whitespace: false,
            timeout: Duration::from_secs(10),
            runs: 1,
        };
        let r = run(&opts).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(r.total, 2);
        assert_eq!(r.matched, 1);
        let bad = r.cases.iter().find(|c| !c.ok).unwrap();
        assert!(bad.input.ends_with("b.txt"));
        assert_eq!(bad.first_diff.as_ref().unwrap().old, "HELLO");
    }

    #[cfg(unix)]
    fn one_case(name: &str, file: &str, old: &str, new: &str, secs: u64) -> Result<DiffReport> {
        let dir = std::env::temp_dir().join(format!("riir-diff-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(file), "hello\n").unwrap();
        let report = run(&DiffOptions {
            old: old.into(),
            new: new.into(),
            inputs: vec![dir.clone()],
            compare_stderr: false,
            ignore_trailing_whitespace: false,
            timeout: Duration::from_secs(secs),
            runs: 3,
        });
        std::fs::remove_dir_all(&dir).ok();
        report
    }

    #[cfg(unix)]
    #[test]
    fn never_reports_parity_for_broken_comparisons() {
        for (old, new) in [
            ("riir-no-such-program", "riir-no-such-other"),
            (r"printf '\377'", r"printf '\376'"),
            ("kill -SEGV $$", "kill -ABRT $$"),
            ("kill -SEGV $$", "kill -SEGV $$"),
        ] {
            let r = one_case("broken", "a.txt", old, new, 10).unwrap();
            assert_eq!(r.matched, 0, "{old} vs {new}");
            assert!(r.speedup.is_none());
        }
    }

    #[cfg(unix)]
    #[test]
    fn hostile_file_names_are_not_executed() {
        let marker = std::env::temp_dir().join(format!("riir-pwned-{}", std::process::id()));
        let name = format!("$(touch riir-pwned-{}).txt", std::process::id());
        let cmd = format!("cd {} && cat {{}}", std::env::temp_dir().display());
        let r = one_case("inject", &name, &cmd, &cmd, 10).unwrap();
        assert_eq!(r.matched, 1);
        assert!(!marker.exists());
        assert!(one_case("quoted", "a.txt", "cat \"{}\"", "cat {}", 10).is_err());
        assert!(one_case("quoted1", "a.txt", "cat {}", "cat '{}'", 10).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn timeout_covers_background_children() {
        let start = Instant::now();
        let r = one_case("hang", "a.txt", "sleep 20 & echo hi", "sleep 20; true", 1).unwrap();
        assert_eq!(r.matched, 0);
        assert!(start.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn claims_speed_only_beyond_the_noise() {
        let ms = Duration::from_millis;
        assert_eq!(judge(&[(ms(100), ms(20)); 3], 2), Speed::Faster);
        assert_eq!(judge(&[(ms(20), ms(100)); 3], 2), Speed::Slower);
        // One run proves nothing, rounds that disagree neither, nor do microseconds.
        assert_eq!(judge(&[(ms(100), ms(20))], 2), Speed::Inconclusive);
        let mixed = [(ms(100), ms(20)), (ms(90), ms(100))];
        assert_eq!(judge(&mixed, 2), Speed::Inconclusive);
        assert_eq!(judge(&[(ms(3), ms(2)); 3], 10), Speed::Inconclusive);
        assert_eq!(median(vec![ms(9), ms(1), ms(2)]), ms(2));
    }

    #[cfg(unix)]
    #[test]
    fn identical_programs_are_never_faster() {
        let r = one_case("same", "a.txt", "cat", "cat", 10).unwrap();
        assert_eq!(r.runs, 3);
        assert_eq!(r.speed, Some(Speed::Inconclusive));
    }
}
