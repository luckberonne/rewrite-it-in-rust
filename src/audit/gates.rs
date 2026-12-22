//! The part of `cargo riir audit` that asks whether a port does the work itself: its flags, its
//! section of the report and its gates.

use super::{AuditReport, Kind, Options};
use crate::ui::{bold, cyan, dim, red, yellow};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, clap::Args)]
pub struct RealPort {
    /// Look for code of the original program (a file or directory) in the port's strings and in
    /// the files it includes.
    #[arg(long, value_name = "PATH")]
    pub original: Option<PathBuf>,
    /// Also look for these files, such as expected outputs, in the port. The inputs of a
    /// `riir.toml` in PATH are always looked for.
    #[arg(long, value_name = "PATH")]
    pub corpus: Vec<PathBuf>,
    /// Exit with an error when more pieces of the original's code than this are in the port.
    #[arg(long, value_name = "N", requires = "original")]
    pub max_original: Option<usize>,
    /// Exit with an error when more pieces of the corpus than this are in the port.
    #[arg(long, value_name = "N")]
    pub max_answers: Option<usize>,
    /// Exit with an error when more dependencies than this can run code that is not Rust.
    #[arg(long, value_name = "N")]
    pub max_runtimes: Option<usize>,
}

impl RealPort {
    pub fn options(&self) -> Options {
        Options {
            original: self.original.clone(),
            corpus: self.corpus.clone(),
        }
    }

    /// Why the gates fail, one line each.
    pub fn failures(&self, r: &AuditReport) -> Vec<String> {
        let mut failures = Vec::new();
        let over = |max: Option<usize>, n: usize| max.filter(|max| n > *max);
        let original = r.original.as_ref().map_or(0, |o| o.code);
        if let Some(max) = over(self.max_original, original) {
            failures.push(format!(
                "{original} piece(s) of the original's code in the port (max {max})"
            ));
        }
        match &r.corpus {
            Some(corpus) => {
                let answers = corpus.unexplained();
                if let Some(max) = over(self.max_answers, answers) {
                    failures.push(format!(
                        "{answers} piece(s) of the corpus in the port (max {max})"
                    ));
                }
            }
            None if self.max_answers.is_some() => failures.push(
                "--max-answers has no corpus to look for: give --corpus, or inputs in riir.toml"
                    .to_string(),
            ),
            None => {}
        }
        if let Some(max) = over(self.max_runtimes, r.runtimes.len()) {
            failures.push(format!(
                "{} dependencies can run code that is not Rust (max {max})",
                r.runtimes.len()
            ));
        }
        failures
    }
}

/// Print what the port shares with the original and with the corpus, `top` pieces of each.
pub fn print(r: &AuditReport, top: usize) {
    if let Some(o) = &r.original {
        println!();
        println!(
            "  {} {}",
            bold("Shared with the original:"),
            dim(&format!(
                "{}, {} files{}",
                o.path,
                o.files,
                left_out(o.files_left_out)
            ))
        );
        let code = format!("{} piece(s) of its code", o.code);
        if o.code == 0 {
            println!("   {code}");
        } else {
            println!("   {}", red(&code));
        }
        for p in o.pieces.iter().filter(|p| p.kind == Kind::Code).take(top) {
            piece(&p.port, &p.original, p.chars, &p.start);
        }
        more(o.code, top);
        for (kind, n, what) in [
            (
                Kind::Data,
                o.data,
                "from files not read as code: tables, documentation, unknown languages",
            ),
            (
                Kind::Text,
                o.text,
                "from its strings and comments: usage, messages, licences, SQL",
            ),
        ] {
            if n > 0 {
                println!("   {n} piece(s) {what}");
            }
            // One is enough to go and look: these are the same on purpose more often than not.
            for p in o.pieces.iter().filter(|p| p.kind == kind).take(1) {
                piece(&p.port, &p.original, p.chars, &p.start);
            }
        }
    }
    if let Some(c) = &r.corpus {
        println!();
        println!(
            "  {} {}",
            bold("Shared with the parity corpus:"),
            dim(&format!("{} files{}", c.files, left_out(c.files_left_out)))
        );
        let answers = c.unexplained();
        let line = format!("{answers} piece(s) of its text");
        println!("   {}", if answers == 0 { line } else { yellow(&line) });
        let unexplained = c.answers.iter().filter(|a| a.in_original != Some(true));
        for a in unexplained.take(top) {
            piece(&a.port, &a.corpus, a.chars, &a.start);
        }
        more(answers, top);
        let said = c.answers.len() - answers;
        if said > 0 {
            println!("   {said} more that the original has in its sources too, like a usage text");
        }
    }
    if !r.not_compared.is_empty() {
        println!();
        println!("  {}", bold("Not compared:"));
        for n in r.not_compared.iter().take(top) {
            println!("   {n}");
        }
        more(r.not_compared.len(), top);
    }
}

fn piece(port: &str, other: &str, chars: usize, start: &str) {
    println!(
        "     {} = {other} {}",
        cyan(port),
        dim(&format!("({chars} characters)"))
    );
    println!("       {}", dim(start));
}

fn left_out(n: usize) -> String {
    match n {
        0 => String::new(),
        n => format!(", {n} binary or very large not compared"),
    }
}

fn more(n: usize, top: usize) {
    if n > top {
        println!(
            "     {}",
            dim(&format!("… {} more, see --top and --json", n - top))
        );
    }
}
