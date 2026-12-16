//! `cargo riir diff`: differential testing. Run the old and the new program on
//! the same inputs and compare exit codes, stdout and (optionally) stderr.

use anyhow::{Context, Result, bail};
use serde::Serialize;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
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
    pub cases: Vec<CaseResult>,
}

struct RunOutput {
    stdout: Vec<u8>,
    stderr: Vec<u8>,
    code: Option<i32>,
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

fn shell_quote(s: &str) -> String {
    if cfg!(windows) {
        format!("\"{}\"", s.replace('"', "\\\""))
    } else {
        format!("'{}'", s.replace('\'', "'\\''"))
    }
}

fn run_one(template: &str, input: &Path, timeout: Duration) -> RunOutput {
    let use_stdin = !template.contains("{}");
    let cmd = template.replace("{}", &shell_quote(&input.to_string_lossy()));
    let mut command = if cfg!(windows) {
        let mut c = Command::new("cmd");
        c.args(["/C", &cmd]);
        c
    } else {
        let mut c = Command::new("sh");
        c.args(["-c", &cmd]);
        c
    };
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
    let mut out_pipe = child.stdout.take();
    let mut err_pipe = child.stderr.take();
    let out_reader = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(p) = out_pipe.as_mut() {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });
    let err_reader = thread::spawn(move || {
        let mut buf = Vec::new();
        if let Some(p) = err_pipe.as_mut() {
            let _ = p.read_to_end(&mut buf);
        }
        buf
    });

    let mut timed_out = false;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                timed_out = true;
                break child.wait().ok();
            }
            Ok(None) => thread::sleep(Duration::from_millis(2)),
            Err(_) => break None,
        }
    };
    let elapsed = start.elapsed();
    RunOutput {
        stdout: out_reader.join().unwrap_or_default(),
        stderr: err_reader.join().unwrap_or_default(),
        code: status.and_then(|s| s.code()),
        timed_out,
        elapsed,
        spawn_error: None,
    }
}

fn normalize(bytes: &[u8], trim: bool) -> Vec<String> {
    let text = String::from_utf8_lossy(bytes);
    let mut lines: Vec<String> = text
        .split('\n')
        .map(|l| {
            if trim {
                l.trim_end().to_string()
            } else {
                l.to_string()
            }
        })
        .collect();
    if trim {
        while lines.last().is_some_and(|l| l.is_empty()) {
            lines.pop();
        }
    }
    lines
}

fn clip(s: &str) -> String {
    const MAX: usize = 160;
    if s.chars().count() > MAX {
        format!("{}…", s.chars().take(MAX).collect::<String>())
    } else {
        s.to_string()
    }
}

fn first_diff(stream: &str, old: &[String], new: &[String]) -> Option<FirstDiff> {
    let n = old.len().max(new.len());
    (0..n).find_map(|i| {
        let a = old.get(i);
        let b = new.get(i);
        (a != b).then(|| FirstDiff {
            stream: stream.to_string(),
            line: i + 1,
            old: a
                .map(|s| clip(s))
                .unwrap_or_else(|| "<end of output>".to_string()),
            new: b
                .map(|s| clip(s))
                .unwrap_or_else(|| "<end of output>".to_string()),
        })
    })
}

pub fn run(opts: &DiffOptions) -> Result<DiffReport> {
    let inputs = collect_inputs(&opts.inputs)?;
    let mut cases = Vec::with_capacity(inputs.len());
    let (mut old_total, mut new_total) = (Duration::ZERO, Duration::ZERO);

    for input in &inputs {
        let old = run_one(&opts.old, input, opts.timeout);
        let new = run_one(&opts.new, input, opts.timeout);
        old_total += old.elapsed;
        new_total += new.elapsed;

        let mut problems = Vec::new();
        let mut diff = None;
        for (who, r) in [("old", &old), ("new", &new)] {
            if let Some(e) = &r.spawn_error {
                problems.push(format!("{who} failed to start: {e}"));
            }
            if r.timed_out {
                problems.push(format!(
                    "{who} timed out after {:.1}s",
                    opts.timeout.as_secs_f64()
                ));
            }
        }
        if problems.is_empty() {
            if old.code != new.code {
                problems.push(format!(
                    "exit code differs: old {}, new {}",
                    old.code.map_or("signal".to_string(), |c| c.to_string()),
                    new.code.map_or("signal".to_string(), |c| c.to_string())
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
            old_ms: old.elapsed.as_secs_f64() * 1000.0,
            new_ms: new.elapsed.as_secs_f64() * 1000.0,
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
        speedup: (new_ms > 0.0).then(|| old_total.as_secs_f64() * 1000.0 / new_ms),
        cases,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_first_difference() {
        let a = vec!["x".to_string(), "y".to_string()];
        let b = vec!["x".to_string()];
        let d = first_diff("stdout", &a, &b).unwrap();
        assert_eq!(d.line, 2);
        assert_eq!(d.new, "<end of output>");
        assert!(first_diff("stdout", &a, &a).is_none());
    }

    #[test]
    fn trims_trailing_whitespace_when_asked() {
        assert_eq!(normalize(b"a  \r\nb\n\n", true), vec!["a", "b"]);
        assert_eq!(normalize(b"a\n", false), vec!["a", ""]);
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
        };
        let r = run(&opts).unwrap();
        std::fs::remove_dir_all(&dir).ok();
        assert_eq!(r.total, 2);
        assert_eq!(r.matched, 1);
        let bad = r.cases.iter().find(|c| !c.ok).unwrap();
        assert!(bad.input.ends_with("b.txt"));
        assert_eq!(bad.first_diff.as_ref().unwrap().old, "HELLO");
    }
}
