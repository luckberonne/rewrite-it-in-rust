//! What shrinking tells the person waiting: a short literal of the input and a line of progress.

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
