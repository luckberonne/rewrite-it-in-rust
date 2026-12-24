//! What the slow parts tell whoever waits: how shrinking and running the original go.

use crate::ui::thousands;
use std::io::{IsTerminal, Write};
use std::time::{Duration, Instant};

/// A short input as a literal: `"0\u{301}"`, or `b"\xff"` when it is not text.
pub(super) fn shown(data: &[u8]) -> Option<String> {
    const MAX: usize = 100;
    if let [first, rest @ ..] = data
        && rest.len() > MAX
        && rest.iter().all(|b| b == first)
    {
        return Some(format!("{} times {:?}", data.len(), char::from(*first)));
    }
    (data.len() <= MAX).then(|| match std::str::from_utf8(data) {
        Ok(text) => format!("{text:?}"),
        Err(_) => format!("b\"{}\"", data.escape_ascii()),
    })
}

/// One line on stderr that says how it goes, for people waiting for slow programs.
pub(super) struct Progress {
    terminal: bool,
    next: Instant,
    name: String,
    from: usize,
    best: usize,
    runs: usize,
    shown: bool,
}

impl Progress {
    pub(super) fn new() -> Self {
        Progress {
            terminal: std::io::stderr().is_terminal(),
            next: Instant::now() + Duration::from_secs(1),
            name: String::new(),
            from: 0,
            best: 0,
            runs: 0,
            shown: false,
        }
    }

    pub(super) fn start(&mut self, name: &str, size: usize) {
        self.name = name.to_string();
        self.from = size;
        self.best = size;
        self.runs = 0;
    }

    /// A candidate ran; `smaller` is its size if it is the new best.
    pub(super) fn step(&mut self, smaller: Option<usize>) {
        self.runs += 1;
        self.best = smaller.unwrap_or(self.best);
        if !self.terminal || Instant::now() < self.next {
            return;
        }
        self.next = Instant::now() + Duration::from_millis(200);
        self.shown = true;
        eprint!(
            "\r\x1b[2K  shrinking {}: {} → {} bytes, {} runs",
            self.name,
            thousands(self.from),
            thousands(self.best),
            self.runs
        );
        let _ = std::io::stderr().flush();
    }

    pub(super) fn clear(&mut self) {
        if self.shown {
            eprint!("\r\x1b[2K");
            let _ = std::io::stderr().flush();
        }
    }
}

/// How many cases have run, when only the original does. A person sees one line that changes; a log
/// or an agent, a line from time to time, so that a slow original is not taken for a hung one.
pub(super) struct Count {
    terminal: bool,
    next: Instant,
    every: Duration,
    shown: bool,
}

impl Count {
    pub(super) fn new() -> Self {
        Self::on(std::io::stderr().is_terminal())
    }

    fn on(terminal: bool) -> Self {
        let (first, every) = if terminal {
            (Duration::from_secs(1), Duration::from_millis(200))
        } else {
            (Duration::from_secs(10), Duration::from_secs(30))
        };
        Count {
            terminal,
            next: Instant::now() + first,
            every,
            shown: false,
        }
    }

    /// `done` cases of `total` have run in this round.
    pub(super) fn step(&mut self, done: usize, total: usize, round: usize, rounds: usize) {
        if let Some(line) = self.line(Instant::now(), done, total, round, rounds) {
            eprint!("{line}");
            let _ = std::io::stderr().flush();
        }
    }

    fn line(
        &mut self,
        now: Instant,
        done: usize,
        total: usize,
        round: usize,
        rounds: usize,
    ) -> Option<String> {
        if now < self.next {
            return None;
        }
        self.next = now + self.every;
        let text = format!(
            "  the original: {} of {} cases, run {round} of {rounds}",
            thousands(done),
            thousands(total)
        );
        if self.terminal {
            self.shown = true;
            Some(format!("\r\x1b[2K{text}"))
        } else {
            Some(format!("{text}\n"))
        }
    }
}

impl Drop for Count {
    fn drop(&mut self) {
        if self.shown {
            eprint!("\r\x1b[2K");
            let _ = std::io::stderr().flush();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_slow_original_says_how_far_it_is() {
        let start = Instant::now();
        let after = |s| start + Duration::from_secs(s);
        let mut log = Count::on(false);
        // Nothing for a run that takes no time, and no flood in a log.
        assert_eq!(log.line(after(5), 1, 2000, 1, 2), None);
        let line = "  the original: 1,200 of 2,000 cases, run 1 of 2\n";
        assert_eq!(log.line(after(20), 1200, 2000, 1, 2).as_deref(), Some(line));
        assert_eq!(log.line(after(40), 1300, 2000, 1, 2), None);
        assert!(log.line(after(51), 1400, 2000, 1, 2).is_some());
        let mut person = Count::on(true);
        let line = person.line(after(2), 3, 9, 2, 2).unwrap();
        assert!(line.starts_with('\r') && !line.ends_with('\n'), "{line:?}");
        person.shown = false;
    }
}
