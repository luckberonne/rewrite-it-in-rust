//! A program that died instead of answering: a signal, or the trace its language prints for an
//! error that nothing caught.
//!
//! `diff` tells that a port crashed from how it ended. An original that dies the same way every
//! time agrees with itself, so `--self-check` also reads what it said (see [`super::self_check`]).

use super::compare::{prepare, show_line};
use super::exec::{RunOutput, at, command_line, exit_name};
use super::mask::Side;
use super::own_path;
use super::panics;
use super::{CaseSpec, DiffOptions};
use regex::Regex;
use std::io::Read;
use std::path::Path;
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
    /// The contract says that the original answers like this (`expected_crashes`).
    pub(super) expected: bool,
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
            expected: false,
            replay: None,
        });
    }
    // Each step has its own exit status, in the output; the run has the last one.
    let failed = run.code != Some(0) || run.stepped && failed_step(&run.stdout);
    if !failed {
        return None;
    }
    let perl = Perl {
        named: own_path::names_perl(&opts.old),
        dir: opts.dir.as_deref(),
    };
    let text = String::from_utf8_lossy(&run.printed_err()).into_owned();
    let what = trace(&text, &perl)?;
    // A rule of the contract that takes the trace out of stderr is a way of not comparing it.
    let compared = opts.compare_stderr && {
        let left = prepare(&run.stderr, "stderr", Side::Old, opts).join(&b'\n');
        trace(&String::from_utf8_lossy(&left), &perl).is_some()
    };
    Some(Crash {
        what,
        signal: false,
        compared,
        expected: opts
            .expected_crashes
            .iter()
            .any(|e| text.contains(e.as_str())),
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

/// What is known about `perl` here. A `die` says `at FILE line N.`, and so can an error message,
/// so the file has to be Perl's.
struct Perl<'a> {
    /// The command for the original names `perl`.
    named: bool,
    /// Where the commands run.
    dir: Option<&'a Path>,
}

impl Perl<'_> {
    /// A file that `die` names: by its ending, or, for a script without one that a driver of
    /// another language runs, by its first line, or by what it says when it has no `#!` either.
    fn script(&self, file: &str) -> bool {
        if [".pl", ".pm", ".t"].iter().any(|e| file.ends_with(e)) || file == "-e" {
            return true;
        }
        let path = at(self.dir, Path::new(file));
        let mut head = Vec::new();
        let read = std::fs::File::open(&path).and_then(|f| f.take(4096).read_to_end(&mut head));
        if read.is_err() {
            return false;
        }
        let head = String::from_utf8_lossy(&head);
        match head.lines().next() {
            Some(first) if first.starts_with("#!") => first.contains("perl"),
            _ => path.extension().is_none() && PERL_STATEMENT.is_match(&head),
        }
    }
}

/// A line that only Perl is likely to start with.
static PERL_STATEMENT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^\s*(use (strict|warnings)\b|my\s+[$@%(]|package\s+[\w:]+\s*;|die\s*["'(])"#)
        .unwrap()
});

/// A line of a Node stack: `at f (file.js:3:9)`.
static NODE_FRAME: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s+at .*:\d+:\d+\)?( \{)?$").unwrap());
/// The line that names the error above a stack.
static THROWN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^(Uncaught )?([\w$]+\.)*[\w$]*(Error|Exception)\b").unwrap());
/// The last line of what Node prints when nothing caught an error.
static NODE_END: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^Node\.js v\d+\.").unwrap());
static JAVA_FRAME: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s+at [\w$./<>]+\(([^()]*\.(java|kt|scala):\d+|Native Method|Unknown Source)\)")
        .unwrap()
});
/// An error Ruby did not catch: `t.rb:3:in 'f': message (TypeError)`.
static RUBY: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\S+:\d+:in [`'].*\((?:\w+::)*[A-Z]\w*\)\r?$").unwrap());
/// What Perl adds to the message of a `die` that does not end in a newline.
static PERL: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r" at (.+?) line \d+(, <\w*> (line|chunk) \d+)?\.$").unwrap());
/// The last line of `croak` with a stack, and of `confess`.
static CARP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s+[\w:]+\(.*\) called at .+ line \d+\.?$").unwrap());
/// `die` with a reference and no handler prints the reference.
static THROWN_REF: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^([\w:]+=)?(HASH|ARRAY|SCALAR|CODE)\(0x[0-9a-f]+\)$").unwrap());

/// The first of the lines above a stack that names the error, if a stack follows one.
fn stack<'a>(lines: &[&'a str], frame: &Regex) -> Option<&'a str> {
    let at = lines.iter().position(|l| frame.is_match(l))?;
    // The message can take a few lines.
    let head = lines[..at].iter().rev().take(6);
    head.map(|l| l.trim())
        .find(|l| THROWN.is_match(l) || l.starts_with("Exception in thread"))
}

fn python<'a>(lines: &[&'a str]) -> Option<&'a str> {
    let file = |l: &&str| l.starts_with("  File \"");
    let traced = lines
        .iter()
        .any(|l| l.ends_with("Traceback (most recent call last):"));
    let last = lines.last()?.trim();
    // A script that does not parse has no traceback.
    let syntax = lines.iter().any(file) && last.starts_with("SyntaxError:");
    (traced && lines.iter().any(file) || syntax).then_some(last)
}

fn node<'a>(lines: &[&'a str]) -> Option<&'a str> {
    let last = lines.last()?;
    if NODE_END.is_match(last) {
        // `throw "text"` has no stack, and the text stands above the hint.
        let named = lines.iter().map(|l| l.trim()).find(|l| THROWN.is_match(l));
        let caret = lines.iter().rposition(|l| l.trim().starts_with('^'));
        return named.or_else(|| caret.and_then(|at| lines.get(at + 1)).map(|l| l.trim()));
    }
    // An older Node names no version: it shows the line that threw, with a caret under it. A stack
    // that the program prints by itself has neither.
    let ends = NODE_FRAME.is_match(last) || last.starts_with(' ') || last.starts_with('}');
    let caret = lines.iter().any(|l| l.trim_start().starts_with('^'));
    stack(lines, &NODE_FRAME).filter(|_| ends && caret)
}

fn perl<'a>(lines: &[&'a str], perl: &Perl) -> Option<&'a str> {
    let last = *lines.last()?;
    if CARP.is_match(last) {
        let first = lines.iter().rev().find(|l| !CARP.is_match(l));
        return Some(first.copied().unwrap_or(last).trim());
    }
    if THROWN_REF.is_match(last) {
        return Some(last);
    }
    let found = PERL.captures(last)?;
    // Without `perl` in the command, only a Perl file is taken for where it died.
    let file = found.get(1).map_or("", |m| m.as_str());
    (perl.named || perl.script(file)).then_some(last)
}

/// The language of a trace in `stderr`, and the line that says what happened. Any language can
/// be the one: the command can name a driver, which runs the original and passes its stderr on.
fn trace(stderr: &str, perl_is: &Perl) -> Option<String> {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .collect();
    let go = |l: &&str| l.starts_with("panic: ") || l.starts_with("fatal error: ");
    let found = None
        .or_else(|| {
            panics::place(stderr)?;
            let line = lines.iter().find(|l| l.contains("panicked at "))?;
            Some(("a Rust panic", line.trim()))
        })
        .or_else(|| Some(("a Python traceback", python(&lines)?)))
        .or_else(|| {
            let goroutine = stderr.contains("\ngoroutine ");
            let line = lines.iter().copied().find(go).filter(|_| goroutine)?;
            Some(("a Go panic", line))
        })
        .or_else(|| Some(("a Java stack trace", stack(&lines, &JAVA_FRAME)?)))
        .or_else(|| Some(("a JavaScript stack trace", node(&lines)?)))
        .or_else(|| Some(("a Ruby backtrace", RUBY.find(stderr)?.as_str().trim())))
        .or_else(|| Some(("a Perl error", perl(&lines, perl_is)?)));
    let (language, line) = found?;
    let line = show_line(Some(&line.as_bytes().to_vec()));
    Some(format!("{language}: {line}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ANY: Perl = Perl {
        named: false,
        dir: None,
    };

    fn language(stderr: &str) -> Option<String> {
        trace(stderr, &ANY).map(|t| t.split(':').next().unwrap_or("").to_string())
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
            assert_eq!(trace(stderr, &ANY), None, "{stderr}");
        }
    }

    #[test]
    fn traces_as_the_interpreters_print_them() {
        let node = "\n/w/t.js:1\nfunction f(){ throw \"bad input\" } f()\n              ^\nbad input\n(Use `node --trace-uncaught ...` to show where the exception was thrown)\n\nNode.js v22.24.0\n";
        let carp = "bad input at p.pl line 2.\n\tmain::f() called at p.pl line 2\n\tmain::g() called at p.pl line 2\n";
        for (stderr, what) in [
            (node, "a JavaScript stack trace: bad input"),
            (carp, "a Perl error: bad input at p.pl line 2."),
            (
                "HASH(0x55bc64ad8298)\n",
                "a Perl error: HASH(0x55bc64ad8298)",
            ),
            (
                "  File \"y.py\", line 1\n    def (:\nSyntaxError: invalid syntax\n",
                "a Python traceback: SyntaxError: invalid syntax",
            ),
        ] {
            assert_eq!(trace(stderr, &ANY).as_deref(), Some(what), "{stderr}");
        }
    }

    #[test]
    fn what_only_looks_like_a_trace_is_an_answer() {
        let printed =
            "SyntaxError: bad JSON\n    at JSON.parse (<anonymous>)\n    at main (/w/n.js:3:8)\n";
        let at_line = "config error at settings.ini line 3.\n";
        let linter = "warning: unused variable\n    at app.js:3:9\n1 problem\n";
        for stderr in [printed, at_line, linter] {
            assert_eq!(trace(stderr, &ANY), None, "{stderr}");
        }
    }

    #[test]
    fn a_die_without_an_ending_is_perls_when_perl_is_named() {
        let died = "Died at dsf line 1.\n";
        assert_eq!(trace(died, &ANY), None);
        let named = Perl {
            named: true,
            dir: None,
        };
        assert!(trace(died, &named).is_some());
    }
}
