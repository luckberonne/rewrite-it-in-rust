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
    let speaks = speaks(&opts.old);
    let text = String::from_utf8_lossy(&run.printed_err()).into_owned();
    let what = trace(&text, speaks)?;
    // A rule of the contract that takes the trace out of stderr is a way of not comparing it.
    let compared = opts.compare_stderr && {
        let left = prepare(&run.stderr, "stderr", Side::Old, opts).join(&b'\n');
        trace(&String::from_utf8_lossy(&left), speaks).is_some()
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Speaks {
    Python,
    Node,
    Perl,
    Ruby,
    Java,
}

/// The program or script that `command` runs, and the interpreter named before it: `env A=1
/// python3 -u d.py {}` is `(python3, d.py)`, `./tool conf.ini` is `(None, ./tool)`.
pub(super) fn program(command: &str) -> (Option<&str>, Option<&str>) {
    let bare = |w: &str| w.trim_matches(['\'', '"']).to_string();
    let mut words = command
        .split_whitespace()
        .map(|w| w.trim_matches(['\'', '"']))
        .skip_while(|w| *w == "env" || bare(w).contains('='));
    let Some(first) = words.next() else {
        return (None, None);
    };
    if speaks_of(first).is_none() && !is_shell(first) {
        return (None, Some(first));
    }
    // `-m`, `-c` and `-e` are followed by no file.
    let script = words
        .by_ref()
        .take_while(|w| !matches!(*w, "-m" | "-c" | "-e"))
        .find(|w| !w.starts_with('-'));
    (Some(first), script)
}

fn name(word: &str) -> &str {
    let name = word.rsplit(['/', '\\']).next().unwrap_or(word);
    name.strip_suffix(".exe").unwrap_or(name)
}

fn is_shell(word: &str) -> bool {
    matches!(name(word), "sh" | "bash" | "dash" | "zsh")
}

fn speaks_of(interpreter: &str) -> Option<Speaks> {
    let name = name(interpreter).trim_end_matches(|c: char| c.is_ascii_digit() || c == '.');
    match name {
        "python" | "pypy" => Some(Speaks::Python),
        "node" | "nodejs" => Some(Speaks::Node),
        "perl" => Some(Speaks::Perl),
        "ruby" => Some(Speaks::Ruby),
        "java" => Some(Speaks::Java),
        _ => None,
    }
}

/// The language of the original, when its command tells: then only its traces count.
pub(super) fn speaks(command: &str) -> Option<Speaks> {
    let (interpreter, script) = program(command);
    interpreter.and_then(speaks_of).or_else(|| {
        let end = script?.rsplit_once('.')?.1;
        match end {
            "py" => Some(Speaks::Python),
            "js" | "mjs" | "cjs" => Some(Speaks::Node),
            "pl" => Some(Speaks::Perl),
            "rb" => Some(Speaks::Ruby),
            "jar" => Some(Speaks::Java),
            _ => None,
        }
    })
}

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

fn perl<'a>(lines: &[&'a str], named: bool) -> Option<&'a str> {
    let last = *lines.last()?;
    if CARP.is_match(last) {
        let first = lines.iter().rev().find(|l| !CARP.is_match(l));
        return Some(first.copied().unwrap_or(last).trim());
    }
    if named && THROWN_REF.is_match(last) {
        return Some(last);
    }
    let found = PERL.captures(last)?;
    // Without `perl` in the command, only a Perl file is taken for where it died.
    let file = found.get(1).map_or("", |m| m.as_str());
    let of_perl = [".pl", ".pm", ".t"].iter().any(|e| file.ends_with(e)) || file == "-e";
    (named || of_perl).then_some(last)
}

/// The language of a trace in `stderr`, and the line that says what happened.
fn trace(stderr: &str, speaks: Option<Speaks>) -> Option<String> {
    let lines: Vec<&str> = stderr
        .lines()
        .map(str::trim_end)
        .filter(|l| !l.is_empty())
        .collect();
    let may = |language: Speaks| speaks.is_none_or(|s| s == language);
    let go = |l: &&str| l.starts_with("panic: ") || l.starts_with("fatal error: ");
    let found = None
        .or_else(|| {
            // A native extension can panic under any of the interpreters.
            panics::place(stderr)?;
            let line = lines.iter().find(|l| l.contains("panicked at "))?;
            Some(("a Rust panic", line.trim()))
        })
        .or_else(|| {
            let line = python(&lines).filter(|_| may(Speaks::Python))?;
            Some(("a Python traceback", line))
        })
        .or_else(|| {
            let goroutine = speaks.is_none() && stderr.contains("\ngoroutine ");
            let line = lines.iter().copied().find(go).filter(|_| goroutine)?;
            Some(("a Go panic", line))
        })
        .or_else(|| {
            let line = stack(&lines, &JAVA_FRAME).filter(|_| may(Speaks::Java))?;
            Some(("a Java stack trace", line))
        })
        .or_else(|| {
            let line = node(&lines).filter(|_| may(Speaks::Node))?;
            Some(("a JavaScript stack trace", line))
        })
        .or_else(|| {
            let line = RUBY.find(stderr).filter(|_| may(Speaks::Ruby))?;
            Some(("a Ruby backtrace", line.as_str().trim()))
        })
        .or_else(|| {
            let named = speaks == Some(Speaks::Perl);
            let line = perl(&lines, named).filter(|_| may(Speaks::Perl))?;
            Some(("a Perl error", line))
        });
    let (language, line) = found?;
    let line = show_line(Some(&line.as_bytes().to_vec()));
    Some(format!("{language}: {line}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn language(stderr: &str) -> Option<String> {
        trace(stderr, None).map(|t| t.split(':').next().unwrap_or("").to_string())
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
            assert_eq!(trace(stderr, None), None, "{stderr}");
        }
    }

    #[test]
    fn traces_as_the_interpreters_print_them() {
        let node = "\n/w/t.js:1\nfunction f(){ throw \"bad input\" } f()\n              ^\nbad input\n(Use `node --trace-uncaught ...` to show where the exception was thrown)\n\nNode.js v22.24.0\n";
        let carp = "bad input at p.pl line 2.\n\tmain::f() called at p.pl line 2\n\tmain::g() called at p.pl line 2\n";
        for (stderr, speaks, what) in [
            (node, Speaks::Node, "a JavaScript stack trace: bad input"),
            (
                carp,
                Speaks::Perl,
                "a Perl error: bad input at p.pl line 2.",
            ),
            (
                "HASH(0x55bc64ad8298)\n",
                Speaks::Perl,
                "a Perl error: HASH(0x55bc64ad8298)",
            ),
            (
                "Died at dsf line 1.\n",
                Speaks::Perl,
                "a Perl error: Died at dsf line 1.",
            ),
            (
                "  File \"y.py\", line 1\n    def (:\nSyntaxError: invalid syntax\n",
                Speaks::Python,
                "a Python traceback: SyntaxError: invalid syntax",
            ),
        ] {
            assert_eq!(
                trace(stderr, Some(speaks)).as_deref(),
                Some(what),
                "{stderr}"
            );
        }
    }

    #[test]
    fn what_only_looks_like_a_trace_is_an_answer() {
        let printed =
            "SyntaxError: bad JSON\n    at JSON.parse (<anonymous>)\n    at main (/w/n.js:3:8)\n";
        assert_eq!(trace(printed, Some(Speaks::Node)), None);
        let at_line = "config error at settings.ini line 3.\n";
        let linter = "warning: unused variable\n    at app.js:3:9\n1 problem\n";
        for speaks in [None, Some(Speaks::Python), Some(Speaks::Node)] {
            assert_eq!(trace(at_line, speaks), None, "{speaks:?}");
            assert_eq!(trace(linter, speaks), None, "{speaks:?}");
        }
    }

    #[test]
    fn the_command_says_the_language() {
        for (command, language, script) in [
            (
                "env A=1 python3.12 -u drivers/main.py {}",
                Some(Speaks::Python),
                Some("drivers/main.py"),
            ),
            (
                "perl original/dsf",
                Some(Speaks::Perl),
                Some("original/dsf"),
            ),
            ("./tool.js {}", Some(Speaks::Node), Some("./tool.js")),
            ("./tool --config conf.ini {}", None, Some("./tool")),
            ("sh run.sh {}", None, Some("run.sh")),
            ("python3 -m tool {}", Some(Speaks::Python), None),
        ] {
            assert_eq!(speaks(command), language, "{command}");
            assert_eq!(program(command).1, script, "{command}");
        }
    }
}
