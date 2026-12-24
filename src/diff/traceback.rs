//! A program that died instead of answering: a signal, or the trace its language prints for an
//! error that nothing caught.
//!
//! `diff` tells that a port crashed from how it ended. An original that dies the same way every
//! time agrees with itself, so `--self-check` also reads what it said (see [`super::self_check`]).

use super::compare::{prepare, show_line};
use super::exec::{RunOutput, command_line, exit_name};
use super::mask::Side;
use super::panics;
use super::{CaseSpec, DiffOptions};
use regex::Regex;
use std::sync::LazyLock;

/// How one run of the original died.
#[derive(Debug, Clone)]
pub(super) struct Crash {
    /// `a Python traceback: UnboundLocalError: …`, or `signal 11`.
    pub(super) what: String,
    /// It never exited: no rule about an output makes a port end the same way.
    pub(super) signal: bool,
    /// The trace is in a stderr that the contract compares, so a port would have to print it.
    pub(super) compared: bool,
    /// A command that runs the original into it, once there is one to give.
    pub(super) replay: Option<String>,
}

/// `None`: it answered. An error message and a failing exit status are an answer.
pub(super) fn of(run: &RunOutput, opts: &DiffOptions) -> Option<Crash> {
    if run.signal.is_some() {
        return Some(Crash {
            what: exit_name(run),
            signal: true,
            compared: true,
            replay: None,
        });
    }
    // Each step has its own exit status, in the output; the run has the last one.
    let failed = run.code != Some(0) || run.stepped && failed_step(&run.stdout);
    if !failed {
        return None;
    }
    let what = trace(&String::from_utf8_lossy(&run.printed_err()))?;
    // A rule of the contract that takes the trace out of stderr is a way of not comparing it.
    let compared = opts.compare_stderr && {
        let left = prepare(&run.stderr, "stderr", Side::Old, opts).join(&b'\n');
        trace(&String::from_utf8_lossy(&left)).is_some()
    };
    Some(Crash {
        what,
        signal: false,
        compared,
        replay: None,
    })
}

/// The shell line that runs `command` as `case` does.
pub(super) fn replay_line(command: &str, case: &CaseSpec) -> String {
    let path = |p: &std::path::Path| {
        let p = p.display().to_string().replace('\\', "/");
        if p.contains([' ', '\'', '(', ')', '&', ';', '$']) {
            format!("'{}'", p.replace('\'', r"'\''"))
        } else {
            p
        }
    };
    let mut line = command_line(command, case);
    // Without `{}` the input is piped.
    let mut piped = case.stdin.as_deref();
    match &case.input {
        Some(input) if line.contains("{}") => line = line.replace("{}", &path(input)),
        Some(input) => piped = piped.or(Some(input)),
        None => {}
    }
    match piped {
        Some(file) => format!("{} < {}", line.trim_end(), path(file)),
        None => line.trim_end().to_string(),
    }
}

fn failed_step(stdout: &[u8]) -> bool {
    stdout.split(|b| *b == b'\n').any(|line| {
        line.starts_with(b"== step ") && line.ends_with(b") ==") && !line.ends_with(b"(exit 0) ==")
    })
}

/// A line of a Node or a Java stack: `at f (file.js:3:9)`, `at A.b(A.java:4)`.
static FRAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^\s+at (.*:\d+:\d+\)?|[\w$./<>]+\(([^()]*\.(java|kt|scala):\d+|Native Method|Unknown Source)\))\r?$",
    )
    .unwrap()
});

/// An error Ruby did not catch: `t.rb:3:in 'f': message (TypeError)`.
static RUBY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\S+:\d+:in [`'].*\((?:\w+::)*[A-Z]\w*\)\r?$").unwrap());

/// What Perl adds to the message of a `die` that does not end in a newline.
static PERL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r" at .+ line \d+(, <\w*> (line|chunk) \d+)?\.\s*$").unwrap());

/// The language of a trace in `stderr`, and the line that says what happened.
fn trace(stderr: &str) -> Option<String> {
    let mut lines = stderr.lines().map(str::trim).filter(|l| !l.is_empty());
    let last = || lines.clone().next_back().unwrap_or("");
    let go = |l: &str| l.starts_with("panic: ") || l.starts_with("fatal error: ");
    let (language, line) = if stderr.contains("Traceback (most recent call last)") {
        ("a Python traceback", last())
    } else if panics::place(stderr).is_some() {
        let line = lines.find(|l| l.contains("panicked at "))?;
        ("a Rust panic", line)
    } else if stderr.contains("\ngoroutine ") && lines.clone().any(go) {
        ("a Go panic", lines.find(|l| go(l))?)
    } else if FRAME.is_match(stderr) {
        let names = |l: &&str| l.contains("Error") || l.contains("Exception");
        let line = lines.clone().find(names).unwrap_or_else(last);
        let java = stderr.contains(".java:") || stderr.contains("Exception in thread");
        let language = if java {
            "a Java stack trace"
        } else {
            "a JavaScript stack trace"
        };
        (language, line)
    } else if let Some(found) = RUBY.find(stderr) {
        ("a Ruby backtrace", found.as_str().trim())
    } else if PERL.is_match(last()) {
        ("a Perl error", last())
    } else {
        return None;
    };
    let line = show_line(Some(&line.as_bytes().to_vec()));
    Some(format!("{language}: {line}"))
}

#[cfg(test)]
mod tests {
    use super::trace;

    fn language(stderr: &str) -> Option<String> {
        trace(stderr).map(|t| t.split(':').next().unwrap_or("").to_string())
    }

    #[test]
    fn knows_the_trace_of_each_language() {
        for (stderr, want) in [
            (
                "Traceback (most recent call last):\n  File \"d.py\", line 3, in <module>\nValueError: x\n",
                "a Python traceback",
            ),
            (
                "thread 'main' panicked at src/main.rs:2:5:\nboom\n",
                "a Rust panic",
            ),
            (
                "panic: runtime error: index out of range\n\ngoroutine 1 [running]:\nmain.main()\n",
                "a Go panic",
            ),
            (
                "Exception in thread \"main\" java.lang.RuntimeException: x\n\tat Main.main(Main.java:3)\n",
                "a Java stack trace",
            ),
            (
                "/w/t.js:1\nthrow new Error('x')\n^\n\nError: x\n    at Object.<anonymous> (/w/t.js:1:7)\n    at node:internal/main:28:49\n\nNode.js v22.1.0\n",
                "a JavaScript stack trace",
            ),
            (
                "t.rb:1:in `/': divided by 0 (ZeroDivisionError)\n\tfrom t.rb:1:in `<main>'\n",
                "a Ruby backtrace",
            ),
            (
                "t.rb:1:in 'Integer#/': divided by 0 (ZeroDivisionError)\r\n",
                "a Ruby backtrace",
            ),
            ("Illegal division by zero at t.pl line 3.\n", "a Perl error"),
            (
                "bad input at t.pl line 3, <STDIN> line 1.\n",
                "a Perl error",
            ),
        ] {
            assert_eq!(language(stderr).as_deref(), Some(want), "{stderr}");
        }
    }

    #[test]
    fn an_error_message_is_an_answer() {
        for stderr in [
            "",
            "error: bad number at line 3\n",
            "usage: tool FILE\n",
            "cat: x: No such file or directory\n",
            "look at the line: 3\n",
            "  at 10:30\n",
        ] {
            assert_eq!(trace(stderr), None, "{stderr}");
        }
    }
}
