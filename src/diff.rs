//! `cargo riir diff`: differential testing. Run the old and the new program on
//! the same cases and compare exit codes, stdout and (optionally) stderr.
//!
//! A case is a corpus file, or an entry of a `riir.toml` contract with its own
//! arguments, environment and stdin (see [`crate::contract`]).

use crate::evidence::{Collector, Comparison};
use anyhow::{Context, Result, bail};
use regex::bytes::{Match, Regex};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::fmt::Write as _;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::LazyLock;
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::{Duration, Instant};

/// One comparison: the same input, arguments and environment for both programs.
#[derive(Debug, Clone, Default)]
pub struct CaseSpec {
    /// Shown in reports and matched by [`Accept`] entries.
    pub name: String,
    /// Appended to both commands.
    pub args: String,
    /// Replaces `{}`, or is piped to stdin when the command has no `{}`. Without it, `{}` is dropped.
    pub input: Option<PathBuf>,
    /// Piped to stdin, whatever the command looks like.
    pub stdin: Option<PathBuf>,
    pub env: Vec<(String, String)>,
}

/// A difference kept on purpose. It is counted apart, never hidden.
#[derive(Debug, Clone)]
pub struct Accept {
    pub case: String,
    pub reason: String,
}

#[derive(Debug, Clone)]
pub struct DiffOptions {
    /// Command for the original program. `{}` is replaced by the input path; without `{}` the input is piped to stdin.
    pub old: String,
    pub new: String,
    /// Corpus files or directories: one case per file.
    pub inputs: Vec<PathBuf>,
    pub cases: Vec<CaseSpec>,
    pub compare_stderr: bool,
    pub ignore_trailing_whitespace: bool,
    pub timeout: Duration,
    /// Times each side runs on each case, to measure speed and to check that it always answers the
    /// same. The old/new comparison uses the first run.
    pub runs: usize,
    /// Applied to both outputs before comparing (a timestamp, a temp path…).
    pub replace: Vec<(Regex, String)>,
    /// Numbers that differ by at most this much are equal (relative; absolute below 1).
    pub float_tolerance: Option<f64>,
    pub accept: Vec<Accept>,
    /// Commands run here, and relative paths start here. `None`: the current directory.
    pub dir: Option<PathBuf>,
    /// Extra cases made by mutating the corpus (see [`crate::fuzz`]). 0: none.
    pub fuzz: usize,
    /// Seed for the mutations; `None` picks one, and the report says which.
    pub seed: Option<u64>,
}

impl Default for DiffOptions {
    fn default() -> Self {
        DiffOptions {
            old: String::new(),
            new: String::new(),
            inputs: Vec::new(),
            cases: Vec::new(),
            compare_stderr: false,
            ignore_trailing_whitespace: false,
            timeout: Duration::from_secs(10),
            runs: 3,
            replace: Vec::new(),
            float_tolerance: None,
            accept: Vec::new(),
            dir: None,
            fuzz: 0,
            seed: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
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
    /// The case name: the input path for corpus files.
    pub input: String,
    /// Same exit status and output.
    pub ok: bool,
    /// Why the difference is accepted, when it is.
    pub accepted: Option<String>,
    pub problems: Vec<String>,
    /// A program answered differently when it ran again on this same case.
    pub unstable: bool,
    pub first_diff: Option<FirstDiff>,
    pub old_ms: f64,
    pub new_ms: f64,
    /// Set for generated cases: where they came from and where a failing one was saved.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fuzz: Option<FuzzCase>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FuzzCase {
    /// The corpus case it was mutated from.
    pub from: String,
    pub mutations: Vec<String>,
    /// The failing input, kept so it can join the corpus.
    pub saved: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct FuzzSummary {
    /// `--seed` with this value replays the same inputs.
    pub seed: u64,
    pub requested: usize,
    /// Fewer than requested when the corpus is too small to yield that many distinct inputs.
    pub generated: usize,
    /// Corpus cases used as seeds.
    pub seeds: usize,
    /// Accepted cases left out of the seeds: their mutants would repeat the accepted difference.
    pub accepted_skipped: usize,
    pub matched: usize,
    pub failed: usize,
    /// Where failing inputs were saved, if any failed.
    pub findings: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct DiffReport {
    pub old: String,
    pub new: String,
    pub total: usize,
    pub matched: usize,
    /// Cases that differ in a way the contract accepts.
    pub accepted: usize,
    /// Cases that differ. The command fails when this is not zero.
    pub failed: usize,
    /// Both programs failed without output on every case that would have matched, so those cases
    /// count as failed: a wrong path or flag makes any two programs agree on nothing.
    pub nothing_compared: bool,
    /// Nothing failed, but no matching case printed anything: only exit codes were compared.
    pub only_exit_codes: bool,
    /// What a match means under this contract's rules.
    pub comparison: Comparison,
    /// Accept entries that no longer match a difference.
    pub stale_accepts: Vec<String>,
    pub old_total_ms: f64,
    pub new_total_ms: f64,
    /// old / new wall time. > 1 means the new program is faster.
    pub speedup: Option<f64>,
    pub speed: Option<Speed>,
    pub runs: usize,
    pub cases: Vec<CaseResult>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub fuzz: Option<FuzzSummary>,
}

impl DiffReport {
    /// A failing case where a program changed its answer.
    pub fn has_unstable(&self) -> bool {
        self.cases
            .iter()
            .any(|c| c.unstable && c.accepted.is_none())
    }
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
    /// Each directory and each file once, by its real path: a symlinked directory can point
    /// back up the tree, and overlapping `--inputs` would run the same case twice.
    struct Walk {
        dirs: HashSet<PathBuf>,
        files: HashSet<PathBuf>,
        out: Vec<PathBuf>,
    }
    impl Walk {
        fn file(&mut self, p: PathBuf) {
            let real = std::fs::canonicalize(&p).unwrap_or_else(|_| p.clone());
            if self.files.insert(real) {
                self.out.push(p);
            }
        }
        fn dir(&mut self, dir: &Path) -> Result<()> {
            let real = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
            if !self.dirs.insert(real) {
                return Ok(());
            }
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
                    self.dir(&p)?;
                } else if p.is_file() {
                    self.file(p);
                }
            }
            Ok(())
        }
    }
    let mut walk = Walk {
        dirs: HashSet::new(),
        files: HashSet::new(),
        out: Vec::new(),
    };
    for p in paths {
        if p.is_dir() {
            walk.dir(p)?;
        } else if p.is_file() {
            walk.file(p.clone());
        } else {
            bail!("input not found: {}", p.display());
        }
    }
    if walk.out.is_empty() {
        bail!("no input files found");
    }
    Ok(walk.out)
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

/// `path` as seen from where the commands run.
fn at(dir: Option<&Path>, path: &Path) -> PathBuf {
    dir.map_or_else(|| path.to_path_buf(), |d| d.join(path))
}

/// The shell line for one case. A case without an input drops `{}`; `args` go at the end.
fn command_line(template: &str, case: &CaseSpec) -> String {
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
fn shell(line: &str) -> Command {
    let mut command = Command::new("sh");
    command.args(["-c", &line.replace("{}", "\"$RIIR_INPUT\"")]);
    command
}

/// `Command::args` would escape the quotes as `\"`, which cmd does not understand: the program would
/// get a path with quotes in it. `/S` makes cmd drop the outer pair and keep the rest as written.
#[cfg(windows)]
fn shell(line: &str) -> Command {
    let line = line.replace("{}", "\"%RIIR_INPUT%\"");
    let mut command = Command::new("cmd");
    std::os::windows::process::CommandExt::raw_arg(&mut command, format!("/D /S /C \"{line}\""));
    command
}

/// The path travels in an environment variable, so a hostile file name is never parsed by the shell.
fn shell_command(line: &str, case: &CaseSpec, dir: Option<&Path>) -> Command {
    let mut command = shell(line);
    if let Some(input) = &case.input {
        command.env("RIIR_INPUT", input);
    }
    command.envs(case.env.iter().map(|(k, v)| (k, v)));
    if let Some(dir) = dir {
        command.current_dir(dir);
    }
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

fn run_one(template: &str, case: &CaseSpec, opts: &DiffOptions) -> RunOutput {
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
        timed_out: false,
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
    let mut command = shell_command(&line, case, dir);
    command
        .stdin(if stdin_data.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());

    let timeout = opts.timeout;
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

/// Nothing in the streams that get compared.
fn prints_nothing(r: &RunOutput, opts: &DiffOptions) -> bool {
    r.stdout.trim_ascii().is_empty() && !(opts.compare_stderr && !r.stderr.trim_ascii().is_empty())
}

/// Both programs failed and left nothing to compare. Returns what to report if no other case
/// has any evidence: one case like this is a case (a missing file), a whole run of them is not.
fn silent_failure(old: &RunOutput, new: &RunOutput, opts: &DiffOptions) -> Option<Vec<String>> {
    let quiet = |r: &RunOutput| r.code.is_some_and(|c| c != 0) && prints_nothing(r, opts);
    if !quiet(old) || !quiet(new) {
        return None;
    }
    let mut problems = vec![format!(
        "nothing compared: both exit {} and print nothing to stdout",
        exit_name(old)
    )];
    for (who, r) in [("old", old), ("new", new)] {
        // The last line: a traceback ends with the error.
        let last = r
            .stderr
            .split(|b| *b == b'\n')
            .map(<[u8]>::trim_ascii)
            .rfind(|l| !l.is_empty());
        if let Some(line) = last {
            problems.push(format!("{who} stderr: {}", show_line(Some(&line.to_vec()))));
        }
    }
    Some(problems)
}

/// How run number `run` of a program differs from its first one on the same case.
fn changed_between_runs(
    who: &str,
    first: &RunOutput,
    again: &RunOutput,
    run: usize,
    opts: &DiffOptions,
) -> Option<String> {
    // The first run was fine, so whatever is broken now is news.
    if let Some(problem) = broken(who, again, opts.timeout) {
        return Some(format!("{problem} on run {run}, but not on run 1"));
    }
    if (first.code, first.signal) != (again.code, again.signal) {
        return Some(format!(
            "{who} changes between runs: exit {} on run 1, {} on run {run}",
            exit_name(first),
            exit_name(again)
        ));
    }
    let mut streams = vec![("stdout", &first.stdout, &again.stdout)];
    if opts.compare_stderr {
        streams.push(("stderr", &first.stderr, &again.stderr));
    }
    streams.into_iter().find_map(|(stream, a, b)| {
        if a == b {
            return None;
        }
        let d = first_diff(
            stream,
            &prepare(a, opts),
            &prepare(b, opts),
            opts.float_tolerance,
        )?;
        Some(format!(
            "{who} changes between runs: {stream} line {} is `{}` on run 1, `{}` on run {run}",
            d.line, d.old, d.new
        ))
    })
}

fn clip(s: &str) -> String {
    const MAX: usize = 160;
    if s.chars().count() > MAX {
        format!("{}…", s.chars().take(MAX).collect::<String>())
    } else {
        s.to_string()
    }
}

/// Output lines after the contract's replacements and whitespace rules.
pub(crate) fn prepare(bytes: &[u8], opts: &DiffOptions) -> Vec<Vec<u8>> {
    let mut bytes = bytes.to_vec();
    for (pattern, with) in &opts.replace {
        bytes = pattern.replace_all(&bytes, with.as_bytes()).into_owned();
    }
    normalize(&bytes, opts.ignore_trailing_whitespace)
}

static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?").unwrap());

/// The text around the numbers of a line, and the numbers.
fn split_numbers(line: &[u8]) -> (Vec<&[u8]>, Vec<Match<'_>>) {
    let mut gaps = Vec::new();
    let mut numbers = Vec::new();
    let mut last = 0;
    for m in NUMBER.find_iter(line) {
        gaps.push(&line[last..m.start()]);
        last = m.end();
        numbers.push(m);
    }
    gaps.push(&line[last..]);
    (gaps, numbers)
}

/// The text around the numbers matches. Whitespace counts, with one exception: in a fixed-width
/// column (every number keeps its first or its last position), the padding next to a number that
/// changed may absorb the change (`  0.1` and `0.101`).
fn same_text(a: (&[&[u8]], &[Match<'_>]), b: (&[&[u8]], &[Match<'_>])) -> bool {
    let ((gaps_a, nums_a), (gaps_b, nums_b)) = (a, b);
    if gaps_a == gaps_b {
        return true;
    }
    let in_columns = nums_a
        .iter()
        .zip(nums_b)
        .all(|(x, y)| x.start() == y.start() || x.end() == y.end());
    let changed = |i: usize| nums_a[i].as_bytes() != nums_b[i].as_bytes();
    let blank = |b: &u8| matches!(b, b' ' | b'\t');
    let trim = |gap: &[u8], left: bool, right: bool| -> Vec<u8> {
        let from = if left {
            gap.iter().take_while(|b| blank(b)).count()
        } else {
            0
        };
        let rest = &gap[from..];
        let cut = if right {
            rest.iter().rev().take_while(|b| blank(b)).count()
        } else {
            0
        };
        rest[..rest.len() - cut].to_vec()
    };
    in_columns
        && gaps_a.iter().zip(gaps_b).enumerate().all(|(i, (x, y))| {
            let left = i > 0 && changed(i - 1);
            let right = i < nums_a.len() && changed(i);
            trim(x, left, right) == trim(y, left, right)
        })
}

/// Digits and a sign: a count, an id, a year. Rounding never explains a difference between two.
fn is_integer(m: &Match<'_>) -> bool {
    m.as_bytes()
        .iter()
        .all(|b| b.is_ascii_digit() || matches!(b, b'+' | b'-'))
}

/// Equal lines, or lines whose numbers are within the tolerance and whose text matches. Integers
/// must be equal; an integer against a decimal (`3` and `3.0`) is a comparison of decimals.
fn same_line(a: &[u8], b: &[u8], tolerance: Option<f64>) -> bool {
    if a == b {
        return true;
    }
    let Some(tolerance) = tolerance else {
        return false;
    };
    let ((gaps_a, nums_a), (gaps_b, nums_b)) = (split_numbers(a), split_numbers(b));
    let value = |m: &Match<'_>| -> f64 {
        std::str::from_utf8(m.as_bytes())
            .ok()
            .and_then(|text| text.parse().ok())
            .unwrap_or(f64::NAN)
    };
    nums_a.len() == nums_b.len()
        && same_text((&gaps_a, &nums_a), (&gaps_b, &nums_b))
        && nums_a.iter().zip(&nums_b).all(|(x, y)| {
            if is_integer(x) && is_integer(y) {
                return x.as_bytes() == y.as_bytes();
            }
            let (x, y) = (value(x), value(y));
            (x.is_nan() && y.is_nan()) || (x - y).abs() <= tolerance * x.abs().max(y.abs()).max(1.0)
        })
}

pub(crate) fn first_diff(
    stream: &str,
    old: &[Vec<u8>],
    new: &[Vec<u8>],
    tolerance: Option<f64>,
) -> Option<FirstDiff> {
    let n = old.len().max(new.len());
    (0..n).find_map(|i| {
        let (a, b) = (old.get(i), new.get(i));
        let same = match (a, b) {
            (Some(a), Some(b)) => same_line(a, b, tolerance),
            _ => false,
        };
        (!same).then(|| FirstDiff {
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

fn clean(name: &str) -> &str {
    name.trim_start_matches("./")
}

/// The contract's accept entry for a case, if it has one.
fn accept_for<'a>(opts: &'a DiffOptions, name: &str) -> Option<&'a Accept> {
    opts.accept.iter().find(|a| clean(&a.case) == clean(name))
}

/// Corpus files first, then the contract's own cases. Everything checked before anything runs.
fn build_cases(opts: &DiffOptions) -> Result<Vec<CaseSpec>> {
    let dir = opts.dir.as_deref();
    let mut cases = Vec::new();
    if !opts.inputs.is_empty() {
        let roots: Vec<PathBuf> = opts.inputs.iter().map(|p| at(dir, p)).collect();
        for file in collect_inputs(&roots)? {
            // Relative to where the commands run, so names and paths stay short and portable.
            let rel = dir
                .and_then(|d| file.strip_prefix(d).ok())
                .map_or_else(|| file.clone(), Path::to_path_buf);
            cases.push(CaseSpec {
                name: rel.display().to_string(),
                input: Some(rel),
                ..CaseSpec::default()
            });
        }
    }
    cases.extend(opts.cases.iter().cloned());
    if cases.is_empty() {
        bail!(
            "nothing to compare: give --inputs, or add inputs or [[diff.case]] entries to riir.toml"
        );
    }

    let mut seen = HashSet::new();
    for case in &cases {
        if !seen.insert(clean(&case.name).to_string()) {
            bail!(
                "two cases are called `{}`: give each case its own name",
                case.name
            );
        }
        if quoted_placeholder(&case.args) {
            bail!("case `{}`: don't put quotes around {{}}", case.name);
        }
        if case.input.is_none() && case.args.contains("{}") {
            bail!("case `{}` uses {{}} but has no input", case.name);
        }
        for path in case.input.iter().chain(&case.stdin) {
            if !at(dir, path).is_file() {
                bail!("case `{}`: file not found: {}", case.name, path.display());
            }
        }
    }
    Ok(cases)
}

/// Where failing generated inputs are kept, inside the project.
pub const FINDINGS: &str = ".riir/findings";

/// Generated inputs live in a scratch directory that goes away with the run.
struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Fuzzed {
    seed: u64,
    seeds: usize,
    accepted_skipped: usize,
    _scratch: Scratch,
    /// The case to run, the seed case's name, the mutations and the bytes.
    cases: Vec<(CaseSpec, String, Vec<String>, Vec<u8>)>,
}

/// Mutate the corpus into `opts.fuzz` new cases. A case seeds mutations through its input file
/// or, without one, its stdin file; its arguments and environment carry over. Accepted cases seed
/// nothing: most of their mutants would fail for the reason already on record.
fn fuzz_cases(opts: &DiffOptions, corpus: &[CaseSpec]) -> Result<Fuzzed> {
    let dir = opts.dir.as_deref();
    let seed = opts.seed.unwrap_or_else(crate::fuzz::fresh_seed);
    let mut templates = Vec::new();
    let mut contents = Vec::new();
    let mut accepted_skipped = 0;
    for case in corpus {
        let Some(path) = case.input.as_ref().or(case.stdin.as_ref()) else {
            continue;
        };
        let full = at(dir, path);
        let small = std::fs::metadata(&full).is_ok_and(|m| m.len() <= crate::fuzz::MAX_SEED as u64);
        if !small {
            continue;
        }
        if accept_for(opts, &case.name).is_some() {
            accepted_skipped += 1;
            continue;
        }
        let data =
            std::fs::read(&full).with_context(|| format!("cannot read {}", full.display()))?;
        templates.push(case);
        contents.push(data);
    }
    if templates.is_empty() {
        bail!(
            "--fuzz mutates corpus files (or the stdin files of cases), and there are none of at most {} KiB{}",
            crate::fuzz::MAX_SEED / 1024,
            if accepted_skipped > 0 {
                " outside the [[diff.accept]] entries"
            } else {
                ""
            }
        );
    }
    let scratch =
        Scratch(std::env::temp_dir().join(format!("riir-fuzz-{}-{seed}", std::process::id())));
    let _ = std::fs::remove_dir_all(&scratch.0);
    std::fs::create_dir_all(&scratch.0)
        .with_context(|| format!("cannot create {}", scratch.0.display()))?;
    let mut cases = Vec::new();
    for (i, m) in crate::fuzz::generate(&contents, opts.fuzz, seed)
        .into_iter()
        .enumerate()
    {
        let template = templates[m.from];
        let source = template.input.as_ref().or(template.stdin.as_ref());
        let file = scratch
            .0
            .join(fuzz_file_name(seed, i, source.map(PathBuf::as_path)));
        std::fs::write(&file, &m.data)
            .with_context(|| format!("cannot write {}", file.display()))?;
        let mut spec = template.clone();
        spec.name = format!("fuzz:{seed}:{i}");
        if spec.input.is_some() {
            spec.input = Some(file);
        } else {
            spec.stdin = Some(file);
        }
        let ops = m.ops.iter().map(|o| o.to_string()).collect();
        cases.push((spec, template.name.clone(), ops, m.data));
    }
    Ok(Fuzzed {
        seed,
        seeds: templates.len(),
        accepted_skipped,
        _scratch: scratch,
        cases,
    })
}

/// `fuzz-<seed>-<n>`, with the seed file's extension: some programs look at it.
fn fuzz_file_name(seed: u64, i: usize, source: Option<&Path>) -> String {
    match source.and_then(Path::extension) {
        Some(ext) => format!("fuzz-{seed}-{i}.{}", ext.to_string_lossy()),
        None => format!("fuzz-{seed}-{i}"),
    }
}

/// Keep a failing generated input. Returns its path as reported, or `None` if it can't be written.
fn save_finding(
    opts: &DiffOptions,
    seed: u64,
    i: usize,
    spec: &CaseSpec,
    data: &[u8],
) -> Option<String> {
    let rel = Path::new(FINDINGS).join(fuzz_file_name(
        seed,
        i,
        spec.input.as_deref().or(spec.stdin.as_deref()),
    ));
    let full = at(opts.dir.as_deref(), &rel);
    std::fs::create_dir_all(full.parent()?).ok()?;
    std::fs::write(&full, data).ok()?;
    Some(rel.display().to_string())
}

pub fn run(opts: &DiffOptions) -> Result<DiffReport> {
    if quoted_placeholder(&opts.old) || quoted_placeholder(&opts.new) {
        bail!("don't put quotes around {{}}: the input path is already passed safely quoted");
    }
    let mut specs = build_cases(opts)?;
    let corpus = specs.len();
    let fuzzed = if opts.fuzz > 0 {
        Some(fuzz_cases(opts, &specs)?)
    } else {
        None
    };
    if let Some(f) = &fuzzed {
        specs.extend(f.cases.iter().map(|c| c.0.clone()));
    }
    let mut cases: Vec<CaseResult> = Vec::with_capacity(specs.len());
    // Per case: what to report if it turns out that no case compared anything.
    let mut silent: Vec<Option<Vec<String>>> = Vec::with_capacity(specs.len());
    let mut printed = false;
    let mut evidence = Collector::new(opts);
    let (mut old_total, mut new_total) = (Duration::ZERO, Duration::ZERO);
    let runs = opts.runs.max(1);
    let mut rounds = vec![(Duration::ZERO, Duration::ZERO); runs];
    let mut timed = 0;
    let tolerance = opts.float_tolerance;

    for (index, case) in specs.iter().enumerate() {
        // Whoever goes second finds warmer caches, so take turns.
        let pair = |new_first: bool| {
            if new_first {
                let new = run_one(&opts.new, case, opts);
                (run_one(&opts.old, case, opts), new)
            } else {
                let old = run_one(&opts.old, case, opts);
                (old, run_one(&opts.new, case, opts))
            }
        };
        let (old, new) = pair(index % 2 == 1);
        // Time only corpus cases where both programs ran to completion. Generated cases run once:
        // they are there to find differences, and would skew the speed with odd inputs.
        let generated = index >= corpus;
        let complete = !generated
            && [("old", &old), ("new", &new)]
                .iter()
                .all(|(who, r)| broken(who, r, opts.timeout).is_none() && r.signal.is_none());
        let mut times = vec![(old.elapsed, new.elapsed)];
        // At most one entry per program: the first run that disagrees with run 1.
        let mut changes: [Option<String>; 2] = [None, None];
        if complete {
            for round in 1..runs {
                let (o, n) = pair((index + round) % 2 == 1);
                for (change, (who, first, again)) in changes
                    .iter_mut()
                    .zip([("old", &old, &o), ("new", &new, &n)])
                {
                    if change.is_none() {
                        *change = changed_between_runs(who, first, again, round + 1, opts);
                    }
                }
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
            let (so, sn) = (prepare(&old.stdout, opts), prepare(&new.stdout, opts));
            if let Some(d) = first_diff("stdout", &so, &sn, tolerance) {
                problems.push(format!("stdout differs at line {}", d.line));
                diff = Some(d);
            }
            if opts.compare_stderr {
                let (eo, en) = (prepare(&old.stderr, opts), prepare(&new.stderr, opts));
                if let Some(d) = first_diff("stderr", &eo, &en, tolerance) {
                    problems.push(format!("stderr differs at line {}", d.line));
                    diff.get_or_insert(d);
                }
            }
        }
        let unstable = changes.iter().any(Option::is_some);
        problems.extend(changes.into_iter().flatten());
        let ok = problems.is_empty();
        if ok {
            let mut streams = vec![(&old.stdout[..], &new.stdout[..])];
            if opts.compare_stderr {
                streams.push((&old.stderr[..], &new.stderr[..]));
            }
            evidence.matched(&case.name, &streams, generated);
        }
        // An accepted difference says nothing about the cases that match.
        printed |= ok && !(prints_nothing(&old, opts) && prints_nothing(&new, opts));
        silent.push(if ok {
            silent_failure(&old, &new, opts)
        } else {
            None
        });
        let fuzz = fuzzed.as_ref().filter(|_| generated).map(|f| {
            let i = index - corpus;
            let (spec, from, ops, data) = &f.cases[i];
            FuzzCase {
                from: from.clone(),
                mutations: ops.clone(),
                saved: if ok {
                    None
                } else {
                    save_finding(opts, f.seed, i, spec, data)
                },
            }
        });
        cases.push(CaseResult {
            input: case.name.clone(),
            ok,
            accepted: if ok {
                None
            } else {
                accept_for(opts, &case.name).map(|a| a.reason.clone())
            },
            problems,
            unstable,
            first_diff: diff,
            old_ms: old_time.as_secs_f64() * 1000.0,
            new_ms: new_time.as_secs_f64() * 1000.0,
            fuzz,
        });
    }

    // Nothing failed, and nothing was compared either: not one match has an output behind it.
    let nothing_compared = cases.iter().any(|c| c.ok)
        && cases.iter().zip(&silent).all(|(c, quiet)| {
            if c.ok {
                quiet.is_some()
            } else {
                c.accepted.is_some()
            }
        });
    if nothing_compared {
        for (c, quiet) in cases.iter_mut().zip(silent) {
            if let Some(problems) = quiet {
                c.ok = false;
                c.problems = problems;
                c.accepted = accept_for(opts, &c.input).map(|a| a.reason.clone());
            }
        }
    }

    // An accepted difference that is gone, or that names no case, is a contract out of date.
    let stale_accepts = opts
        .accept
        .iter()
        .filter_map(
            |a| match cases.iter().find(|c| clean(&c.input) == clean(&a.case)) {
                None => Some(format!("`{}`: no case has this name", a.case)),
                Some(c) if c.ok => Some(format!(
                    "`{}`: no longer differs, remove the accept entry",
                    a.case
                )),
                Some(_) => None,
            },
        )
        .collect();

    let fuzz = fuzzed.as_ref().map(|f| {
        let generated = &cases[corpus..];
        let failed: Vec<&CaseResult> = generated
            .iter()
            .filter(|c| !c.ok && c.accepted.is_none())
            .collect();
        FuzzSummary {
            seed: f.seed,
            requested: opts.fuzz,
            generated: generated.len(),
            seeds: f.seeds,
            accepted_skipped: f.accepted_skipped,
            matched: generated.iter().filter(|c| c.ok).count(),
            failed: failed.len(),
            findings: failed
                .iter()
                .any(|c| c.fuzz.as_ref().is_some_and(|z| z.saved.is_some()))
                .then(|| FINDINGS.to_string()),
        }
    });
    let matched = cases.iter().filter(|c| c.ok).count();
    let accepted = cases.iter().filter(|c| c.accepted.is_some()).count();
    let new_ms = new_total.as_secs_f64() * 1000.0;
    Ok(DiffReport {
        old: opts.old.clone(),
        new: opts.new.clone(),
        total: cases.len(),
        matched,
        accepted,
        failed: cases.len() - matched - accepted,
        nothing_compared,
        comparison: evidence.finish(),
        only_exit_codes: matched > 0 && matched + accepted == cases.len() && !printed,
        stale_accepts,
        old_total_ms: old_total.as_secs_f64() * 1000.0,
        new_total_ms: new_ms,
        // Speed means nothing if not a single output matches.
        speedup: (matched > 0 && new_ms > 0.0).then(|| old_total.as_secs_f64() * 1000.0 / new_ms),
        speed: (matched > 0 && new_ms > 0.0).then(|| judge(&rounds, timed)),
        runs: rounds.len(),
        cases,
        fuzz,
    })
}

/// How the speed claim reads in reports.
pub fn speed_text(speedup: Option<f64>, speed: Option<Speed>) -> Option<String> {
    let (s, speed) = (speedup?, speed?);
    Some(match speed {
        Speed::Faster => format!("{s:.1}x faster"),
        Speed::Slower => format!("{:.1}x slower", 1.0 / s),
        Speed::Inconclusive => "inconclusive".to_string(),
    })
}

/// What to do when both programs failed quietly on every case.
pub const NOTHING_COMPARED: &str = "Nothing was compared: both programs fail without output on every input. \
Check the commands and paths, add an input that succeeds, or use --compare-stderr if the error text is the contract.";

/// What a match without any output means.
pub const ONLY_EXIT_CODES: &str = "Only exit codes were compared: no matching case printed anything. \
If they write files, make the commands print them (`tool {} out.json && cat out.json`).";

/// What a pass means when the rules hide every output.
pub const ALL_BLIND: &str = "The outputs match because the contract hides them: no planted change was noticed \
in any case. Narrow the [[diff.replace]] patterns or the float_tolerance.";

/// What to do about programs that change their answer.
pub const UNSTABLE: &str = "A program gave different answers to the same input. Fix it, mask the part that \
changes with [[diff.replace]], or use --runs 1 if the command keeps state between runs.";

/// Why a corpus case is not a seed, for the reports.
pub fn skipped_seeds(f: &FuzzSummary) -> Option<String> {
    (f.accepted_skipped > 0).then(|| {
        format!(
            "{} accepted case(s) not mutated: their mutants would repeat the accepted difference",
            f.accepted_skipped
        )
    })
}

/// A summary to paste into a pull request.
pub fn markdown(r: &DiffReport, show: usize) -> String {
    let mut md = String::new();
    let icon = match r.failed {
        0 if r.only_exit_codes || r.comparison.all_blind() => "⚠️",
        0 => "✅",
        _ => "❌",
    };
    let _ = writeln!(
        md,
        "### {icon} Parity: {}/{} match · {} accepted · {} differ\n",
        r.matched, r.total, r.accepted, r.failed
    );
    let _ = writeln!(md, "- old: `{}`\n- new: `{}`", r.old, r.new);
    let _ = writeln!(md, "- compared: {}", r.comparison.text());
    if let Some(planted) = r.comparison.planted_text() {
        let _ = writeln!(md, "- check of the contract: {planted}");
    }
    if let Some(speed) = speed_text(r.speedup, r.speed) {
        let _ = writeln!(
            md,
            "- speed: {speed} (old {:.2}s, new {:.2}s, median of {} run(s) incl. process start-up)",
            r.old_total_ms / 1000.0,
            r.new_total_ms / 1000.0,
            r.runs
        );
    }
    if let Some(f) = &r.fuzz {
        let _ = writeln!(
            md,
            "- fuzz: {} generated from {} corpus case(s), {} match, {} differ (replay: `--fuzz {} --seed {}`)",
            f.generated, f.seeds, f.matched, f.failed, f.requested, f.seed
        );
        if let Some(skipped) = skipped_seeds(f) {
            let _ = writeln!(md, "- fuzz: {skipped}");
        }
    }
    if r.nothing_compared && r.failed > 0 {
        let _ = writeln!(md, "\n**{NOTHING_COMPARED}**");
    }
    if r.only_exit_codes {
        let _ = writeln!(md, "\n**{ONLY_EXIT_CODES}**");
    }
    if r.failed == 0 && r.comparison.all_blind() {
        let _ = writeln!(md, "\n**{ALL_BLIND}**");
    }
    if r.has_unstable() {
        let _ = writeln!(md, "\n**{UNSTABLE}**");
    }
    let accepted: Vec<_> = r.cases.iter().filter(|c| c.accepted.is_some()).collect();
    if !accepted.is_empty() {
        let _ = writeln!(md, "\n**Accepted differences**\n");
        for c in accepted {
            let _ = writeln!(
                md,
                "- `{}`: {}",
                c.input,
                c.accepted.as_deref().unwrap_or("")
            );
        }
    }
    if !r.stale_accepts.is_empty() {
        let _ = writeln!(md, "\n**Out-of-date accept entries**\n");
        for s in &r.stale_accepts {
            let _ = writeln!(md, "- {s}");
        }
    }
    let failing: Vec<_> = r
        .cases
        .iter()
        .filter(|c| !c.ok && c.accepted.is_none())
        .collect();
    if !failing.is_empty() {
        let _ = writeln!(md, "\n**Differences**\n");
        for c in failing.iter().take(show) {
            let _ = writeln!(md, "- `{}`: {}", c.input, c.problems.join("; "));
            if let Some(z) = &c.fuzz {
                let _ = writeln!(
                    md,
                    "  from `{}`: {}{}",
                    z.from,
                    z.mutations.join(", "),
                    z.saved
                        .as_deref()
                        .map(|p| format!(" → `{p}`"))
                        .unwrap_or_default()
                );
            }
            if let Some(d) = &c.first_diff {
                let _ = writeln!(md, "  ```\n  old: {}\n  new: {}\n  ```", d.old, d.new);
            }
        }
        if failing.len() > show {
            let _ = writeln!(md, "- …and {} more", failing.len() - show);
        }
    }
    let _ = writeln!(md, "\n<sub>cargo riir diff</sub>");
    md
}

/// Text safe inside XML: escaped, and without the control characters XML 1.0 forbids.
fn xml(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\t' | '\n' | '\r' => out.push(c),
            c if (c as u32) < 0x20 || c == '\u{fffe}' || c == '\u{ffff}' => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out
}

fn junit_case(md: &mut String, class: &str, c: &CaseResult) {
    let _ = write!(
        md,
        "    <testcase classname=\"{}\" name=\"{}\" time=\"{:.3}\"",
        xml(class),
        xml(&c.input),
        c.new_ms / 1000.0
    );
    if c.ok {
        md.push_str("/>\n");
        return;
    }
    md.push_str(">\n");
    if let Some(reason) = &c.accepted {
        let _ = writeln!(
            md,
            "      <skipped message=\"accepted in riir.toml: {}\"/>",
            xml(reason)
        );
    } else {
        let mut body = c.problems.join("\n");
        if let Some(z) = &c.fuzz {
            let _ = write!(body, "\nfrom {}: {}", z.from, z.mutations.join(", "));
            if let Some(saved) = &z.saved {
                let _ = write!(body, "\nsaved in {saved}");
            }
        }
        if let Some(d) = &c.first_diff {
            let _ = write!(
                body,
                "\n{} line {}\nold: {}\nnew: {}",
                d.stream, d.line, d.old, d.new
            );
        }
        let _ = writeln!(
            md,
            "      <failure type=\"parity\" message=\"{}\">{}</failure>",
            xml(&c.problems.join("; ")),
            xml(&body)
        );
    }
    md.push_str("    </testcase>\n");
}

/// A JUnit XML report, for CI systems that show test results (GitHub, GitLab, Jenkins…).
/// Corpus and contract cases are one suite, generated cases another. Accepted differences are
/// skipped tests, with their reason; out-of-date accept entries are listed in `system-out`.
pub fn junit(r: &DiffReport) -> String {
    let generated = r.fuzz.as_ref().map_or(0, |f| f.generated);
    let (corpus, fuzzed) = r.cases.split_at(r.cases.len() - generated);
    let mut suites: Vec<(String, &str, &[CaseResult])> =
        vec![("parity".to_string(), "riir.parity", corpus)];
    if let Some(f) = &r.fuzz {
        suites.push((format!("fuzz (seed {})", f.seed), "riir.fuzz", fuzzed));
    }
    let count = |cases: &[CaseResult], pick: fn(&CaseResult) -> bool| {
        cases.iter().filter(|c| pick(c)).count()
    };
    let failed = |c: &CaseResult| !c.ok && c.accepted.is_none();
    let skipped = |c: &CaseResult| c.accepted.is_some();
    let seconds = |cases: &[CaseResult]| cases.iter().map(|c| c.new_ms).sum::<f64>() / 1000.0;

    let mut md = String::from("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    let _ = writeln!(
        md,
        "<testsuites name=\"cargo riir diff\" tests=\"{}\" failures=\"{}\" errors=\"0\" skipped=\"{}\" time=\"{:.3}\">",
        r.cases.len(),
        count(&r.cases, failed),
        count(&r.cases, skipped),
        seconds(&r.cases)
    );
    for (name, class, cases) in suites {
        let _ = writeln!(
            md,
            "  <testsuite name=\"{}\" tests=\"{}\" failures=\"{}\" errors=\"0\" skipped=\"{}\" time=\"{:.3}\">",
            xml(&name),
            cases.len(),
            count(cases, failed),
            count(cases, skipped),
            seconds(cases)
        );
        if class == "riir.parity" {
            let _ = writeln!(
                md,
                "    <properties>\n      <property name=\"old\" value=\"{}\"/>\n      <property name=\"new\" value=\"{}\"/>\n    </properties>",
                xml(&r.old),
                xml(&r.new)
            );
        }
        for c in cases {
            junit_case(&mut md, class, c);
        }
        let lines: Vec<String> = r
            .stale_accepts
            .iter()
            .map(|s| format!("out-of-date accept entry {s}"))
            .chain(r.only_exit_codes.then(|| ONLY_EXIT_CODES.to_string()))
            .chain(
                (!r.comparison.rules.is_empty())
                    .then(|| format!("compared: {}", r.comparison.text())),
            )
            .chain(r.comparison.planted_text())
            .collect();
        if class == "riir.parity" && !lines.is_empty() {
            let _ = writeln!(
                md,
                "    <system-out>{}</system-out>",
                xml(&lines.join("\n"))
            );
        }
        md.push_str("  </testsuite>\n");
    }
    md.push_str("</testsuites>\n");
    md
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_first_difference() {
        let a = vec![b"x".to_vec(), b"y".to_vec()];
        let b = vec![b"x".to_vec()];
        let d = first_diff("stdout", &a, &b, None).unwrap();
        assert_eq!(d.line, 2);
        assert_eq!(d.new, "<end of output>");
        assert!(first_diff("stdout", &a, &a, None).is_none());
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
            runs: 1,
            ..DiffOptions::default()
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
            timeout: Duration::from_secs(secs),
            ..DiffOptions::default()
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

    #[test]
    fn tolerates_float_noise_only_when_asked() {
        assert!(same_line(b"pi = 3.14159", b"pi = 3.14160", Some(1e-5)));
        assert!(!same_line(b"pi = 3.14159", b"pi = 3.14160", None));
        assert!(!same_line(b"pi = 3.1", b"pi = 3.2", Some(1e-3)));
        // Absolute below 1, relative above.
        assert!(same_line(b"0.0000001", b"0", Some(1e-6)));
        assert!(same_line(b"1000000.0", b"1000000.5", Some(1e-6)));
        assert!(same_line(b"NaN inf", b"NaN inf", Some(0.1)));
        assert!(!same_line(b"total 3", b"count 3", Some(0.1)));
    }

    #[test]
    fn float_tolerance_is_not_whitespace_tolerance() {
        let same = |a: &str, b: &str| same_line(a.as_bytes(), b.as_bytes(), Some(1e-3));
        // Without a number that changed, whitespace is part of the output.
        assert!(!same("    child: a  b", "child: a b"));
        assert!(!same("  x 1", "x 1"));
        assert!(!same("x 1 ", "x 1"));
        // Not even next to one, unless the columns explain it.
        assert!(!same("      - 0.1", "- 0.10001"));
        assert!(!same("        0.1", "0.10001"));
        assert!(!same("x 0.1\r", "x 0.10001"));
        // Right-aligned, left-aligned, and free-form text around a number that got longer.
        assert!(same("a     0.1 |", "a 0.10001 |"));
        assert!(same("0.1     | b", "0.10001 | b"));
        assert!(same("x=0.1 y=2", "x=0.10001 y=2"));
        assert!(!same("x=0.1  y=2", "x=0.10001 y=3"));
    }

    #[test]
    fn float_tolerance_is_for_decimals() {
        let same = |a: &str, b: &str| same_line(a.as_bytes(), b.as_bytes(), Some(1e-6));
        assert!(!same("id=1000000001", "id=1000000002"));
        // Equal once parsed as f64.
        assert!(!same("9007199254740993", "9007199254740992"));
        assert!(!same("2024-01-02 0.5", "2024-01-03 0.5"));
        assert!(same("total 3", "total 3.0"));
        assert!(same("1e+16", "10000000000000000"));
        assert!(same("7 0.1", "7 0.10000001"));
    }

    #[cfg(unix)]
    #[test]
    fn a_port_that_is_right_only_sometimes_is_not_parity() {
        let dir = scratch("unstable");
        std::fs::write(dir.join("a.txt"), "x\n").unwrap();
        // Right the first time, wrong from then on.
        let flaky =
            |then: &str| format!("if [ -e seen ]; then {then}; else touch seen; cat {{}}; fi");
        let run_with = |new: String, runs: usize, replace: &[(&str, &str)]| {
            let _ = std::fs::remove_file(dir.join("seen"));
            run(&DiffOptions {
                old: "cat {}".into(),
                new,
                inputs: vec!["a.txt".into()],
                dir: Some(dir.clone()),
                runs,
                timeout: Duration::from_secs(1),
                replace: replace
                    .iter()
                    .map(|(p, w)| (Regex::new(p).unwrap(), (*w).to_string()))
                    .collect(),
                ..DiffOptions::default()
            })
            .unwrap()
        };
        let r = run_with(flaky("echo y"), 3, &[]);
        assert_eq!((r.matched, r.failed), (0, 1), "{r:?}");
        assert!(r.cases[0].unstable && r.has_unstable());
        assert_eq!(
            r.cases[0].problems,
            ["new changes between runs: stdout line 1 is `x` on run 1, `y` on run 2"]
        );
        assert!(markdown(&r, 5).contains(UNSTABLE));

        let r = run_with(flaky("cat {}; exit 3"), 2, &[]);
        assert!(
            r.cases[0].problems[0].contains("exit 0 on run 1, 3 on run 2"),
            "{r:?}"
        );
        let r = run_with(flaky("sleep 5"), 2, &[]);
        assert!(r.cases[0].problems[0].contains("timed out"), "{r:?}");
        assert!(r.cases[0].problems[0].contains("not on run 1"), "{r:?}");

        // Masked, or run once because the command keeps state: nothing to report.
        assert_eq!(run_with(flaky("echo y"), 3, &[("[xy]", "_")]).matched, 1);
        assert_eq!(run_with(flaky("echo y"), 1, &[]).matched, 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn says_when_only_exit_codes_were_compared() {
        let r = one_case("quiet", "a.txt", "cat {} > /dev/null", "true", 10).unwrap();
        assert_eq!((r.matched, r.failed), (1, 0), "{r:?}");
        assert!(r.only_exit_codes);
        let md = markdown(&r, 5);
        assert!(md.contains("⚠️") && md.contains(ONLY_EXIT_CODES), "{md}");
        assert!(junit(&r).contains("Only exit codes were compared"));

        let r = one_case("loud", "a.txt", "cat", "cat", 10).unwrap();
        assert!(!r.only_exit_codes);
        let r = one_case("quiet-diff", "a.txt", "true", "false", 10).unwrap();
        assert!(!r.only_exit_codes && r.failed == 1);

        // The output of an accepted difference is no evidence for the rest.
        let case = |name: &str, args: &str| CaseSpec {
            name: name.into(),
            args: args.into(),
            ..CaseSpec::default()
        };
        let r = run(&DiffOptions {
            old: "true".into(),
            new: "printf".into(),
            cases: vec![case("quiet", "''"), case("kept", "x")],
            accept: vec![Accept {
                case: "kept".into(),
                reason: "known".into(),
            }],
            runs: 1,
            ..DiffOptions::default()
        })
        .unwrap();
        assert_eq!((r.matched, r.accepted, r.failed), (1, 1, 0), "{r:?}");
        assert!(r.only_exit_codes && markdown(&r, 5).contains(ONLY_EXIT_CODES));
    }

    #[cfg(unix)]
    #[test]
    fn says_what_a_match_means() {
        let dir = scratch("loose");
        std::fs::write(dir.join("a.txt"), "x\n").unwrap();
        let mut opts = DiffOptions {
            old: "echo result 1 at 10:30".into(),
            new: "echo result 2 at 10:31".into(),
            inputs: vec!["a.txt".into()],
            dir: Some(dir.clone()),
            replace: vec![(Regex::new(r"\d+:\d+").unwrap(), "<time>".into())],
            runs: 1,
            ..DiffOptions::default()
        };
        assert_eq!(run(&opts).unwrap().failed, 1);
        // The wrong port passes once the mask is wide enough, and the report tells.
        opts.replace = vec![(Regex::new(".+").unwrap(), "<masked>".into())];
        let r = run(&opts).unwrap();
        assert_eq!((r.matched, r.comparison.inexact), (1, 1));
        assert!(r.comparison.all_blind());
        let md = markdown(&r, 5);
        assert!(md.contains("⚠️") && md.contains(ALL_BLIND), "{md}");
        assert!(md.contains("replace `.+` (1)"), "{md}");
        assert!(junit(&r).contains("replace `.+` (1)"));

        opts.new = opts.old.clone();
        opts.replace.clear();
        let md = markdown(&run(&opts).unwrap(), 5);
        assert!(
            md.contains("- compared: exit code and stdout, byte for byte"),
            "{md}"
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn agreeing_on_nothing_is_not_parity() {
        let fail = |who: &str| format!("echo '{who}: bad flag' >&2; exit 2");
        let r = one_case("silent", "a.txt", &fail("old"), &fail("new"), 10).unwrap();
        assert_eq!((r.matched, r.failed), (0, 1), "{r:?}");
        assert!(r.nothing_compared && r.speedup.is_none());
        let problems = r.cases[0].problems.join("\n");
        assert!(problems.contains("both exit 2"), "{problems}");
        assert!(problems.contains("old stderr: old: bad flag"), "{problems}");
        assert!(markdown(&r, 5).contains(NOTHING_COMPARED));
        assert!(junit(&r).contains("nothing compared"));

        // An error is fine evidence next to a case that works…
        let dir = scratch("silent");
        std::fs::write(dir.join("a.txt"), "x\n").unwrap();
        let mut opts = DiffOptions {
            old: "cat".into(),
            new: "cat".into(),
            inputs: vec!["a.txt".into()],
            cases: vec![CaseSpec {
                name: "missing file".into(),
                args: "nope.txt".into(),
                ..CaseSpec::default()
            }],
            dir: Some(dir.clone()),
            runs: 1,
            ..DiffOptions::default()
        };
        let r = run(&opts).unwrap();
        assert_eq!((r.matched, r.nothing_compared), (2, false), "{r:?}");
        // …or when its text is compared, or when the contract says why it is enough.
        opts.inputs.clear();
        assert!(run(&opts).unwrap().nothing_compared);
        opts.compare_stderr = true;
        assert_eq!(run(&opts).unwrap().matched, 1);
        opts.compare_stderr = false;
        opts.accept = vec![Accept {
            case: "missing file".into(),
            reason: "only the exit code matters".into(),
        }];
        let r = run(&opts).unwrap();
        assert_eq!((r.accepted, r.failed), (1, 0), "{r:?}");
        assert!(r.stale_accepts.is_empty(), "{r:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn accepted_cases_do_not_seed_the_fuzzer() {
        let dir = scratch("fuzz-accept");
        std::fs::write(dir.join("bug.txt"), "#\n").unwrap();
        std::fs::write(dir.join("fine.txt"), "words here\n").unwrap();
        let mut opts = DiffOptions {
            old: "cat".into(),
            new: "tr '#' '+'".into(),
            inputs: vec!["bug.txt".into(), "fine.txt".into()],
            accept: vec![Accept {
                case: "./bug.txt".into(),
                reason: "known".into(),
            }],
            dir: Some(dir.clone()),
            runs: 1,
            fuzz: 30,
            seed: Some(1),
            ..DiffOptions::default()
        };
        let r = run(&opts).unwrap();
        let fuzz = r.fuzz.as_ref().unwrap();
        assert_eq!((fuzz.seeds, fuzz.accepted_skipped), (1, 1));
        assert!(
            r.cases
                .iter()
                .filter_map(|c| c.fuzz.as_ref())
                .all(|f| f.from == "fine.txt")
        );
        assert!(markdown(&r, 5).contains("1 accepted case(s) not mutated"));

        opts.inputs = vec!["bug.txt".into()];
        let err = run(&opts).unwrap_err().to_string();
        assert!(err.contains("[[diff.accept]]"), "{err}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("riir-contract-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[cfg(unix)]
    #[test]
    fn cases_carry_args_env_and_stdin() {
        let dir = scratch("cases");
        std::fs::write(dir.join("in.txt"), "piped\n").unwrap();
        let opts = DiffOptions {
            old: "sh -c 'echo \"$0 $GREETING\"; cat'".into(),
            new: "sh -c 'echo \"$0 $GREETING\"; cat'".into(),
            cases: vec![CaseSpec {
                name: "greets".into(),
                args: "--loud".into(),
                stdin: Some("in.txt".into()),
                env: vec![("GREETING".into(), "hola".into())],
                ..CaseSpec::default()
            }],
            dir: Some(dir.clone()),
            runs: 1,
            ..DiffOptions::default()
        };
        let r = run(&opts).unwrap();
        assert_eq!((r.matched, r.total), (1, 1), "{r:?}");

        // The new side ignores the environment: the case must catch it.
        let opts = DiffOptions {
            new: "sh -c 'echo \"$0 hello\"; cat'".into(),
            ..opts
        };
        let r = run(&opts).unwrap();
        assert_eq!(r.failed, 1);
        assert_eq!(r.cases[0].first_diff.as_ref().unwrap().old, "--loud hola");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn replace_and_accept_settle_known_differences() {
        let dir = scratch("accept");
        std::fs::write(dir.join("a.txt"), "x\n").unwrap();
        std::fs::write(dir.join("b.txt"), "y\n").unwrap();
        let mut opts = DiffOptions {
            old: "echo \"run $$\"; cat".into(),
            new: "echo \"run $$\"; tr x X".into(),
            inputs: vec!["a.txt".into(), "b.txt".into()],
            replace: vec![(Regex::new(r"run \d+").unwrap(), "run PID".into())],
            dir: Some(dir.clone()),
            runs: 1,
            ..DiffOptions::default()
        };
        let r = run(&opts).unwrap();
        assert_eq!((r.matched, r.failed), (1, 1), "{r:?}");

        opts.accept = vec![
            Accept {
                case: "a.txt".into(),
                reason: "the port shouts on purpose".into(),
            },
            Accept {
                case: "./b.txt".into(),
                reason: "fixed long ago".into(),
            },
            Accept {
                case: "gone.txt".into(),
                reason: "removed".into(),
            },
        ];
        let r = run(&opts).unwrap();
        assert_eq!((r.matched, r.accepted, r.failed), (1, 1, 0), "{r:?}");
        assert_eq!(r.stale_accepts.len(), 2, "{:?}", r.stale_accepts);
        assert!(r.stale_accepts[0].contains("no longer differs"));
        assert!(r.stale_accepts[1].contains("no case"));
        let md = markdown(&r, 5);
        assert!(md.contains("1/2 match · 1 accepted · 0 differ"), "{md}");
        assert!(md.contains("the port shouts on purpose"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn unreadable_input_is_never_parity() {
        use std::os::unix::fs::PermissionsExt;
        let dir = scratch("unreadable");
        let file = dir.join("secret.txt");
        std::fs::write(&file, "x\n").unwrap();
        std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o000)).unwrap();
        if std::fs::read(&file).is_ok() {
            // Running as root: permissions don't apply, nothing to test.
            let _ = std::fs::remove_dir_all(&dir);
            return;
        }
        let opts = DiffOptions {
            old: "cat".into(),
            new: "cat".into(),
            inputs: vec![file],
            runs: 1,
            ..DiffOptions::default()
        };
        let r = run(&opts).unwrap();
        assert_eq!((r.matched, r.failed), (0, 1), "{r:?}");
        assert!(r.cases[0].problems[0].contains("cannot read"), "{r:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn symlinked_and_overlapping_inputs_count_once() {
        let dir = scratch("links");
        std::fs::create_dir_all(dir.join("corpus/sub")).unwrap();
        std::fs::write(dir.join("corpus/a.txt"), "a\n").unwrap();
        std::fs::write(dir.join("corpus/sub/b.txt"), "b\n").unwrap();
        // A loop back up the tree, and a second name for the same directory.
        std::os::unix::fs::symlink(dir.join("corpus"), dir.join("corpus/sub/loop")).unwrap();
        std::os::unix::fs::symlink(dir.join("corpus/sub"), dir.join("corpus/again")).unwrap();
        let files = collect_inputs(&[dir.join("corpus"), dir.join("corpus/a.txt")]).unwrap();
        let names: Vec<_> = files
            .iter()
            .map(|f| f.strip_prefix(&dir).unwrap().display().to_string())
            .collect();
        assert_eq!(names, ["corpus/a.txt", "corpus/again/b.txt"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn rejects_broken_case_lists() {
        let dir = scratch("broken");
        let base = DiffOptions {
            old: "cat".into(),
            new: "cat".into(),
            dir: Some(dir.clone()),
            ..DiffOptions::default()
        };
        let case = |name: &str, args: &str| CaseSpec {
            name: name.into(),
            args: args.into(),
            ..CaseSpec::default()
        };
        let err = |opts: DiffOptions| run(&opts).unwrap_err().to_string();
        assert!(err(base.clone()).contains("nothing to compare"));
        let twice = DiffOptions {
            cases: vec![case("a", ""), case("a", "-n")],
            ..base.clone()
        };
        assert!(err(twice).contains("two cases"));
        let placeholder = DiffOptions {
            cases: vec![case("a", "{}")],
            ..base.clone()
        };
        assert!(err(placeholder).contains("no input"));
        let missing = DiffOptions {
            cases: vec![CaseSpec {
                stdin: Some("nope.txt".into()),
                ..case("a", "")
            }],
            ..base
        };
        assert!(err(missing).contains("file not found"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn case(input: &str, ok: bool, accepted: Option<&str>) -> CaseResult {
        CaseResult {
            input: input.into(),
            ok,
            accepted: accepted.map(Into::into),
            problems: if ok {
                vec![]
            } else {
                vec!["stdout differs at line 1".into()]
            },
            unstable: false,
            first_diff: (!ok).then(|| FirstDiff {
                stream: "stdout".into(),
                line: 1,
                old: "a<b & \"c\"".into(),
                new: "nul\u{0}here".into(),
            }),
            old_ms: 1.0,
            new_ms: 2.0,
            fuzz: None,
        }
    }

    #[test]
    fn junit_counts_escapes_and_splits_fuzz() {
        let mut fuzzed = case("fuzz:9:0", false, None);
        fuzzed.fuzz = Some(FuzzCase {
            from: "corpus/a.txt".into(),
            mutations: vec!["insert unicode".into()],
            saved: Some(".riir/findings/fuzz-9-0.txt".into()),
        });
        let r = DiffReport {
            old: "python3 old.py {}".into(),
            new: "./new {}".into(),
            total: 4,
            matched: 1,
            accepted: 1,
            failed: 2,
            nothing_compared: false,
            only_exit_codes: false,
            comparison: Comparison::default(),
            stale_accepts: vec!["`gone`: no case has this name".into()],
            old_total_ms: 0.0,
            new_total_ms: 0.0,
            speedup: None,
            speed: None,
            runs: 1,
            cases: vec![
                case("a.txt", true, None),
                case("b.txt", false, Some("kept <on purpose>")),
                case("c.txt", false, None),
                fuzzed,
            ],
            fuzz: Some(FuzzSummary {
                seed: 9,
                requested: 1,
                generated: 1,
                seeds: 3,
                accepted_skipped: 0,
                matched: 0,
                failed: 1,
                findings: Some(FINDINGS.into()),
            }),
        };
        let x = junit(&r);
        assert!(x.starts_with("<?xml"));
        assert!(x.contains("<testsuites name=\"cargo riir diff\" tests=\"4\" failures=\"2\" errors=\"0\" skipped=\"1\""), "{x}");
        assert!(
            x.contains("<testsuite name=\"parity\" tests=\"3\" failures=\"1\""),
            "{x}"
        );
        assert!(
            x.contains("<testsuite name=\"fuzz (seed 9)\" tests=\"1\" failures=\"1\""),
            "{x}"
        );
        assert!(
            x.contains("<skipped message=\"accepted in riir.toml: kept &lt;on purpose&gt;\"/>"),
            "{x}"
        );
        assert!(x.contains("old: a&lt;b &amp; &quot;c&quot;"), "{x}");
        assert!(x.contains("nul\\u{0}here"), "{x}");
        assert!(!x.contains('\u{0}'));
        assert!(x.contains("from corpus/a.txt: insert unicode"), "{x}");
        assert!(
            x.contains("<system-out>out-of-date accept entry `gone`"),
            "{x}"
        );
        assert_eq!(x.matches("<testcase ").count(), 4);
        assert_eq!(x.matches("</testcase>").count(), 3);
    }
}
