//! How a case fails, without what is particular to its input.
//!
//! Two inputs with the same [`Signature`] fail the same way: the programs end the same way, with
//! the same error, and the same outputs start to differ in the same manner. Most likely it is the
//! same bug, but that is a guess. Shrinking uses it so as not to slide from one failure into
//! another: the empty file fails too, in most programs, only not for the reason being looked at.

use super::compare::{compared, counted, difference, first_difference, prepare};
use super::exec::{CaseRun, RunOutput};
use super::mask::Side;
use super::steps::step_exits;
use super::{DiffOptions, FileProblem, Written, panics};
use std::borrow::Cow;
use std::fmt;

/// Error text beyond this is not read: what matters is at the start, or on the last line.
const MAX_ERROR_TEXT: usize = 64 * 1024;

/// Words of an error message that are kept. Later ones tend to be about the input.
const MESSAGE_WORDS: usize = 5;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Signature {
    old: Ending,
    new: Ending,
    /// The outputs that differ. Empty if a program did not finish, since then they mean nothing.
    outputs: Vec<(&'static str, Change)>,
    /// How the first file that differs does, and its text.
    file: Option<(FileProblem, Option<Change>)>,
    /// The steps before the last where the port died, or whose exit a mask hides: `step 1 `x`: old
    /// 0, new 3`. The endings are those of the last step.
    steps: Vec<String>,
}

/// How a program ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Ending {
    /// The command is not there or can't run: nothing to do with the input.
    NotStarted,
    TimedOut,
    /// It ended, and left a process behind that did not.
    Lingers,
    TooMuchOutput,
    Exit {
        code: Option<i32>,
        signal: Option<i32>,
        /// What kind of error it reported, when it failed.
        error: Option<String>,
    },
}

/// How two outputs start to differ.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Change {
    /// The new output ends where the old one goes on.
    NewStops,
    /// The new output goes on where the old one ends.
    NewGoesOn,
    FinalNewline,
    /// The same lines in another order.
    Order,
    Number,
    LetterCase,
    Spacing,
    Text(Text, Text),
}

/// What is there where two lines part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Text {
    LineEnd,
    Word,
    Symbol,
    Unicode,
    /// Bytes that are not UTF-8, or the character that replaces them.
    Broken,
}

impl Signature {
    /// `None` when the case matches.
    pub(super) fn of(run: &CaseRun, files: &Written<'_>, opts: &DiffOptions) -> Option<Self> {
        let opts = &*counted(run, opts);
        let (old, new) = (Ending::of(&run.old), Ending::of(&run.new));
        let mut outputs = Vec::new();
        let mut file = None;
        let mut steps = Vec::new();
        if old.finished() && new.finished() {
            for (name, a, b) in compared(run, opts) {
                // Its first line that differs may be one that the entry forgives.
                if opts.compare_as(name).is_some() {
                    if let Some(d) = difference(name, a, b, opts) {
                        let change = Change::in_line(d.old.as_bytes(), d.new.as_bytes());
                        outputs.push((name, change));
                    }
                    continue;
                }
                let (a, b) = (
                    prepare(a, name, Side::Old, opts),
                    prepare(b, name, Side::New, opts),
                );
                if let Some(at) = first_difference(&a, &b, opts.float_tolerance) {
                    outputs.push((name, Change::at(&a, &b, at)));
                }
            }
            let exits = step_exits(run);
            let last = exits.len().saturating_sub(1);
            steps = exits[..last]
                .iter()
                .filter(|s| s.crash().is_some() || s.hidden(opts))
                .map(|s| format!("{}: old {}, new {}", s.label(), s.old, s.new))
                .collect();
            file = files.diffs.first().map(|d| {
                let text = d.first_diff.as_ref();
                let change = text.map(|t| Change::in_line(t.old.as_bytes(), t.new.as_bytes()));
                (d.problem, change)
            });
        }
        let crashed = [&old, &new].iter().all(|e| e.crashed());
        let fails = !old.finished()
            || !new.finished()
            || crashed
            || (run.old.code, run.old.signal) != (run.new.code, run.new.signal)
            || !outputs.is_empty()
            || file.is_some()
            || !steps.is_empty();
        fails.then_some(Signature {
            old,
            new,
            outputs,
            file,
            steps,
        })
    }

    /// In words that hold for as long as the port fails like this, whatever else is edited in it.
    pub(super) fn lasting(mut self, run: &CaseRun) -> String {
        self.old.forget_the_line(&run.old);
        let panicked = self.new.forget_the_line(&run.new);
        // What is missing from the output of a port that dies depends on how far it got.
        if self.old != self.new && (panicked || self.new.crashed()) {
            self.outputs.clear();
            self.file = None;
        }
        self.to_string()
    }

    pub(super) fn new_ending(&self) -> &Ending {
        &self.new
    }

    pub(super) fn old_ending(&self) -> &Ending {
        &self.old
    }

    pub(super) fn has_timeout(&self) -> bool {
        self.old.takes_forever() || self.new.takes_forever()
    }

    /// Something other than the input is wrong, so no other input would tell more.
    pub(super) fn is_setup_problem(&self) -> bool {
        [&self.old, &self.new].contains(&&Ending::NotStarted)
    }
}

impl Ending {
    pub(super) fn of(run: &RunOutput) -> Self {
        if run.spawn_error.is_some() || matches!(run.code, Some(126 | 127 | 9009)) {
            Ending::NotStarted
        } else if run.timed_out.is_some() {
            Ending::TimedOut
        } else if run.lingers.is_some() {
            Ending::Lingers
        } else if run.truncated {
            Ending::TooMuchOutput
        } else {
            Ending::Exit {
                code: run.code,
                signal: run.signal,
                error: (run.code != Some(0))
                    .then(|| error_kind(&run.stderr))
                    .flatten(),
            }
        }
    }

    /// Name a panic by its file and message. False if there was none.
    fn forget_the_line(&mut self, run: &RunOutput) -> bool {
        if let Ending::Exit {
            error: Some(error), ..
        } = self
            && let Some(panic) = panics::lasting(&head(&run.stderr))
        {
            *error = panic;
            return true;
        }
        false
    }

    /// It showed nothing until the timeout, whatever that was.
    pub(super) fn takes_forever(&self) -> bool {
        matches!(self, Ending::TimedOut | Ending::Lingers)
    }

    fn finished(&self) -> bool {
        matches!(self, Ending::Exit { .. })
    }

    fn crashed(&self) -> bool {
        matches!(
            self,
            Ending::Exit {
                signal: Some(_),
                ..
            }
        )
    }
}

/// The kind of error in a program's stderr: where a Rust program panicked, the type of an
/// exception, or the first words of the message. Never the values in it, which come from the input.
fn error_kind(stderr: &[u8]) -> Option<String> {
    let head = head(stderr);
    if let Some(place) = panics::place(&head) {
        return Some(format!("panic at {place}"));
    }
    if head.contains("Traceback (most recent call last)") {
        let tail = &stderr[stderr.len().saturating_sub(MAX_ERROR_TEXT)..];
        let tail = String::from_utf8_lossy(tail);
        let last = tail
            .lines()
            .rfind(|l| l.starts_with(|c: char| c.is_alphabetic()))?;
        let kind = last.split([':', ' ']).next().unwrap_or(last);
        return Some(kind.to_string());
    }
    let exception = head
        .split(|c: char| !(c.is_alphanumeric() || matches!(c, '.' | '_' | '$')))
        .find(|w| {
            ["Error", "Exception"]
                .iter()
                .any(|end| w.len() > end.len() && w.ends_with(end))
        });
    if let Some(name) = exception {
        return Some(name.to_string());
    }
    let line = head.lines().map(str::trim).find(|l| !l.is_empty())?;
    let words: Vec<&str> = line
        .split_whitespace()
        .filter(|w| !w.contains(['/', '\\']))
        .take_while(|w| w.chars().all(|c| c.is_ascii() && !is_value(c)))
        .take(MESSAGE_WORDS)
        .collect();
    (!words.is_empty()).then(|| words.join(" "))
}

/// The part of an error text that is read.
fn head(stderr: &[u8]) -> Cow<'_, str> {
    String::from_utf8_lossy(&stderr[..stderr.len().min(MAX_ERROR_TEXT)])
}

/// A quote or a digit: from here on, an error message is likely to repeat the input.
fn is_value(c: char) -> bool {
    c.is_ascii_digit() || matches!(c, '"' | '\'' | '`' | '<' | '[' | '(')
}

impl Change {
    fn at(old: &[Vec<u8>], new: &[Vec<u8>], at: usize) -> Self {
        // `a\n` is the line `a` and an empty rest: there, too, the output has ended.
        let ended = |lines: &[Vec<u8>]| {
            lines
                .get(at)
                .is_none_or(|l| l.is_empty() && at + 1 == lines.len())
        };
        match (ended(old), ended(new)) {
            (true, true) => Change::FinalNewline,
            (true, false) => Change::NewGoesOn,
            (false, true) => Change::NewStops,
            (false, false) if same_lines(old, new) => Change::Order,
            (false, false) => Change::in_line(&old[at], &new[at]),
        }
    }

    fn in_line(old: &[u8], new: &[u8]) -> Self {
        let mut at = old.iter().zip(new).take_while(|(a, b)| a == b).count();
        // Back to the start of a character whose first bytes are the same.
        let inside = |line: &[u8]| line.get(at).is_some_and(|b| b & 0xc0 == 0x80);
        if inside(old) || inside(new) {
            at = old[..at]
                .iter()
                .rposition(|b| b & 0xc0 != 0x80)
                .unwrap_or(0);
        }
        let (a, b) = (char_at(old, at), char_at(new, at));
        // Numbers line up on the right: `10` and ` 9` part at a digit and a blank.
        let blanks = |line: &[u8]| {
            let rest = line[at..].iter();
            rest.take_while(|b| b.is_ascii_whitespace()).count()
        };
        let (gap_a, gap_b) = (blanks(old), blanks(new));
        let (x, y) = (at + gap_a, at + gap_b);
        let (number_a, number_b) = (number(old, x), number(new, y));
        // Or a number goes on in one line and has ended in the other.
        let ended = at > 0 && old[..at].last().is_some_and(u8::is_ascii_digit);
        let both = (ended || !number_a.is_empty()) && (ended || !number_b.is_empty());
        if number_a != number_b && both {
            return Change::Number;
        }
        if let (Some(Ok(a)), Some(Ok(b))) = (a, b)
            && a.to_lowercase().eq(b.to_lowercase())
        {
            return Change::LetterCase;
        }
        if gap_a + gap_b > 0 && old.get(x) == new.get(y) {
            return Change::Spacing;
        }
        Change::Text(Text::of(a), Text::of(b))
    }
}

fn same_lines(old: &[Vec<u8>], new: &[Vec<u8>]) -> bool {
    if old.len() != new.len() {
        return false;
    }
    let sorted = |lines: &[Vec<u8>]| {
        let mut all: Vec<Vec<u8>> = lines.to_vec();
        all.sort_unstable();
        all
    };
    sorted(old) == sorted(new)
}

/// The character at `at`, or the byte if it isn't one. `None`: the line has ended.
fn char_at(line: &[u8], at: usize) -> Option<Result<char, u8>> {
    let rest = line.get(at..).filter(|r| !r.is_empty())?;
    let chunk = rest.utf8_chunks().next()?;
    Some(chunk.valid().chars().next().ok_or(rest[0]))
}

fn digit(line: &[u8], at: usize) -> bool {
    line.get(at).is_some_and(u8::is_ascii_digit)
}

/// The number that starts at `at`, or that goes on from there. Empty if there is none.
fn number(line: &[u8], at: usize) -> &[u8] {
    let sign = line.get(at).is_some_and(|b| b"+-.".contains(b)) && digit(line, at + 1);
    let from = at + usize::from(sign);
    let digits = line[from..]
        .iter()
        .take_while(|b| b.is_ascii_digit() || **b == b'.')
        .count();
    &line[at..from + digits]
}

impl Text {
    fn of(c: Option<Result<char, u8>>) -> Self {
        match c {
            None => Text::LineEnd,
            Some(Err(_) | Ok(char::REPLACEMENT_CHARACTER)) => Text::Broken,
            Some(Ok(c)) if c.is_ascii_alphanumeric() => Text::Word,
            Some(Ok(c)) if c.is_ascii() => Text::Symbol,
            Some(Ok(_)) => Text::Unicode,
        }
    }
}

impl fmt::Display for Signature {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.old == self.new {
            write!(f, "both: {}", self.old)?;
        } else {
            write!(f, "old: {}, new: {}", self.old, self.new)?;
        }
        for step in &self.steps {
            write!(f, "; {step}")?;
        }
        for (name, change) in &self.outputs {
            write!(f, "; {name}: {change}")?;
        }
        if let Some((problem, change)) = &self.file {
            let text = match problem {
                FileProblem::Missing => "one is missing",
                FileProblem::Extra => "one more",
                FileProblem::Kind => "another kind of file",
                FileProblem::Content => "contents",
                FileProblem::Target => "a link to another place",
                FileProblem::Permissions => "permissions",
                FileProblem::Unreadable => "one can't be read",
            };
            write!(f, "; files: {text}")?;
            if let Some(change) = change {
                write!(f, ", {change}")?;
            }
        }
        Ok(())
    }
}

impl fmt::Display for Ending {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Ending::NotStarted => f.write_str("can't run"),
            Ending::TimedOut => f.write_str("timeout"),
            Ending::Lingers => f.write_str("a process left running"),
            Ending::TooMuchOutput => f.write_str("too much output"),
            Ending::Exit {
                code,
                signal,
                error,
            } => {
                match (code, signal) {
                    (Some(code), _) => write!(f, "exit {code}")?,
                    (None, Some(signal)) => write!(f, "signal {signal}")?,
                    (None, None) => f.write_str("no exit code")?,
                }
                match error {
                    Some(error) => write!(f, " ({error})"),
                    None => Ok(()),
                }
            }
        }
    }
}

impl fmt::Display for Change {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Change::NewStops => f.write_str("the new one ends early"),
            Change::NewGoesOn => f.write_str("the new one goes on"),
            Change::FinalNewline => f.write_str("the final newline"),
            Change::Order => f.write_str("the order of the lines"),
            Change::Number => f.write_str("a number"),
            Change::LetterCase => f.write_str("upper and lower case"),
            Change::Spacing => f.write_str("spacing"),
            Change::Text(old, new) if old == new => write!(f, "{old}"),
            Change::Text(old, new) => write!(f, "{old} became {new}"),
        }
    }
}

impl fmt::Display for Text {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Text::LineEnd => "the end of a line",
            Text::Word => "text",
            Text::Symbol => "a symbol",
            Text::Unicode => "non-ASCII text",
            Text::Broken => "undecodable text",
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(old: &[u8], new: &[u8]) -> Option<Change> {
        let opts = DiffOptions::default();
        let (a, b) = (
            prepare(old, "stdout", Side::Old, &opts),
            prepare(new, "stdout", Side::New, &opts),
        );
        first_difference(&a, &b, None).map(|at| Change::at(&a, &b, at))
    }

    #[test]
    fn tells_how_outputs_differ() {
        use Text::*;
        let cases: [(&[u8], &[u8], Change); 28] = [
            (b"a\nb\n", b"a\n", Change::NewStops),
            (b"a\n", b"", Change::NewStops),
            (b"", b"a\n", Change::NewGoesOn),
            (b"a\nb", b"a\n", Change::NewStops),
            (b"a\n", b"a", Change::FinalNewline),
            (b"b\na\n", b"a\nb\n", Change::Order),
            (b"n 10\n", b"n 9\n", Change::Number),
            (b"n 10\n", b"n 1\n", Change::Number),
            (b"3\n", b"3.0\n", Change::Number),
            (b"-1\n", b"1\n", Change::Number),
            (b"10 x\n", b"1 x\n", Change::Number),
            (b"  10 x\n", b"   9 x\n", Change::Number),
            (b"  90 b\n", b"   9 a\n", Change::Number),
            (b"   9 b\n", b" 9 b\n", Change::Spacing),
            (b"5 b\n", b"b\n", Change::Text(Word, Word)),
            (b"5a\n", b"5b\n", Change::Text(Word, Word)),
            (b"Abc\n", b"abc\n", Change::LetterCase),
            ("É\n".as_bytes(), "é\n".as_bytes(), Change::LetterCase),
            (b"a b\n", b"a  b\n", Change::Spacing),
            (b"a b\n", b"ab\n", Change::Spacing),
            (b"a \n", b"a\n", Change::Spacing),
            (b"a\r\n", b"a\n", Change::Spacing),
            (b"foo bar\n", b"foo\n", Change::Text(Symbol, LineEnd)),
            (
                "caf\u{e9}\n".as_bytes(),
                b"caf\n",
                Change::Text(Unicode, LineEnd),
            ),
            (
                "\u{e9}\n".as_bytes(),
                "\u{e8}\n".as_bytes(),
                Change::Text(Unicode, Unicode),
            ),
            (
                "x\u{fffd}\n".as_bytes(),
                b"x\xe9\n",
                Change::Text(Broken, Broken),
            ),
            (
                "\u{e9}\n".as_bytes(),
                b"\xc3\n",
                Change::Text(Unicode, Broken),
            ),
            (b"a:1\n", b"a=1\n", Change::Text(Symbol, Symbol)),
        ];
        for (old, new, want) in cases {
            let shown = (String::from_utf8_lossy(old), String::from_utf8_lossy(new));
            assert_eq!(change(old, new), Some(want), "{shown:?}");
        }
        assert_eq!(change(b"same\n", b"same\n"), None);
    }

    #[test]
    fn names_the_error_and_not_the_input() {
        let kind = |s: &str| error_kind(s.as_bytes());
        let panic = |thread: u32, value: &str| {
            format!(
                "\nthread 'main' ({thread}) panicked at src/main.rs:7:52:\ncalled `Result::unwrap()` on an `Err` value: {value}\nnote: run with"
            )
        };
        assert_eq!(
            kind(&panic(12, "x")).as_deref(),
            Some("panic at src/main.rs:7:52")
        );
        assert_eq!(kind(&panic(12, "x")), kind(&panic(998, "another")));
        assert_eq!(
            kind("thread 'main' panicked at 'oh', src/main.rs:5:10\nnote: x").as_deref(),
            Some("panic at src/main.rs:5:10")
        );
        assert_eq!(
            kind("Traceback (most recent call last):\n  File \"t.py\", line 3, in <module>\n    raise ValueError(x)\njson.decoder.JSONDecodeError: Expecting value: line 1 column 1 (char 0)\n").as_deref(),
            Some("json.decoder.JSONDecodeError")
        );
        assert_eq!(
            kind("Exception in thread \"main\" java.lang.NumberFormatException: For input string: \"x\"\n\tat A.main(A.java:3)").as_deref(),
            Some("java.lang.NumberFormatException")
        );
        assert_eq!(
            kind("/srv/t.js:3\n  throw x\n  ^\n\nTypeError: x is not a function\n    at f")
                .as_deref(),
            Some("TypeError")
        );
        assert_eq!(
            kind("tool: /tmp/riir-1/a.txt: bad number '12x' at line 3").as_deref(),
            Some("tool: bad number")
        );
        assert_eq!(
            kind("Error: ParseIntError { kind: InvalidDigit }").as_deref(),
            Some("ParseIntError")
        );
        assert_eq!(
            kind("panic: runtime error: index out of range [5] with length 3\n\ngoroutine 1")
                .as_deref(),
            Some("panic: runtime error: index out")
        );
        assert_eq!(kind(""), None);
        assert_eq!(kind("  \n\n"), None);
        assert_eq!(kind("'x'"), None);
    }
}
