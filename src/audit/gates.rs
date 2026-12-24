//! The part of `cargo riir audit` that asks whether a port does the work itself: its flags, its
//! section of the report and its gates.

use super::{AuditReport, Kind, Options};
use crate::ui::{bold, cyan, dim, red, yellow};
use std::path::PathBuf;

#[derive(Debug, Clone, Default, clap::Args)]
pub struct RealPort {
    /// Look for code of the original program (a file or directory) in the port's strings and in
    /// the files it includes. With a `riir.toml` in PATH, the report also says what the gate's
    /// audit check fails on.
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
    /// Exit with an error when more gaps than this are certain: `todo!()`, a panic that says
    /// "not implemented", an empty body where the original does work.
    #[arg(long, value_name = "N")]
    pub max_gaps: Option<usize>,
}

impl RealPort {
    pub fn options(&self) -> Options {
        Options {
            original: self.original.clone(),
            corpus: self.corpus.clone(),
            ..Options::default()
        }
    }

    /// Why the gates fail, one line each. A gate that had nothing to look at checked nothing, so
    /// it fails too.
    pub fn failures(&self, r: &AuditReport) -> Vec<String> {
        [
            self.max_original.and_then(|max| original_gate(r, max)),
            self.max_answers.and_then(|max| answers_gate(r, max)),
            self.max_runtimes.and_then(|max| runtimes_gate(r, max)),
            self.max_gaps
                .and_then(|max| super::gap_report::gate(r, max)),
        ]
        .into_iter()
        .flatten()
        .collect()
    }
}

/// The first of these that nobody could read. Whatever was found, there may be more in it.
fn blind_spot(gate: &str, missing: &[&[String]]) -> Option<String> {
    let all: Vec<&String> = missing.iter().copied().flatten().collect();
    let first = all.first()?;
    let more = match all.len() {
        1 => String::new(),
        n => format!(" and {} more", n - 1),
    };
    Some(format!("{gate}: could not be read: {first}{more}"))
}

fn original_gate(r: &AuditReport, max: usize) -> Option<String> {
    let o = r.original.as_ref()?;
    if o.code > max {
        return Some(format!(
            "{} piece(s) of the original's code in the port (max {max})",
            o.code
        ));
    }
    if o.programs == 0 {
        return Some(format!(
            "--max-original has no code to look for: none of the {} file(s) read in {} is a \
             program of some length in a language riir knows",
            o.files, o.path
        ));
    }
    blind_spot("--max-original", &[&o.unreadable, &r.unreadable])
}

/// What to do about a message of `failures` that says the check could not look, as opposed to
/// finding a copy: the port is not at fault, the check has nothing to read. `None` for a finding.
pub fn blind_spot_fix(message: &str) -> Option<&'static str> {
    const FIXES: &[(&str, &str)] = &[
        (
            "has no text to look for",
            "add to the corpus (`inputs` in riir.toml, or --corpus) a file with 40 or more characters, such as an expected output: shorter files cannot show a copied answer",
        ),
        (
            "has no corpus to look for",
            "give the corpus: `inputs` in riir.toml, or --corpus",
        ),
        (
            "has no code to look for",
            "point --original at the original's sources: it needs a program of some length in a language riir knows",
        ),
        (
            "found no Cargo.toml",
            "audit the directory that has the port's Cargo.toml",
        ),
        (
            ": could not be read: ",
            "make that file readable (permissions, encoding), or take it out of the folder",
        ),
    ];
    FIXES
        .iter()
        .find(|(m, _)| message.contains(m))
        .map(|(_, f)| *f)
}

fn answers_gate(r: &AuditReport, max: usize) -> Option<String> {
    let Some(corpus) = &r.corpus else {
        return Some(
            "--max-answers has no corpus to look for: give --corpus, or inputs in riir.toml"
                .to_string(),
        );
    };
    let answers = corpus.unexplained();
    if answers > max {
        return Some(format!(
            "{answers} piece(s) of the corpus in the port (max {max})"
        ));
    }
    if corpus.long_enough == 0 {
        return Some(format!(
            "--max-answers has no text to look for: none of the {} file(s) of the corpus is long \
             enough to recognise",
            corpus.files + corpus.files_left_out
        ));
    }
    blind_spot("--max-answers", &[&corpus.unreadable, &r.unreadable])
}

fn runtimes_gate(r: &AuditReport, max: usize) -> Option<String> {
    if r.runtimes.len() > max {
        return Some(format!(
            "{} dependencies can run code that is not Rust (max {max})",
            r.runtimes.len()
        ));
    }
    if r.manifests == 0 {
        return Some(
            "--max-runtimes found no Cargo.toml: audit the directory that has it".to_string(),
        );
    }
    blind_spot("--max-runtimes", &[&r.unreadable])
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
    super::gap_report::print(r, top);
    let original = r.original.iter().flat_map(|o| &o.unreadable);
    let corpus = r.corpus.iter().flat_map(|c| &c.unreadable);
    let lost: Vec<String> = original
        .chain(corpus)
        .chain(&r.unreadable)
        .filter(|path| !r.not_compared.contains(path))
        .map(|path| format!("{path}: could not be read"))
        .chain(r.not_compared.iter().cloned())
        .collect();
    if !lost.is_empty() {
        println!();
        println!("  {}", bold("Not compared:"));
        for n in lost.iter().take(top) {
            println!("   {n}");
        }
        more(lost.len(), top);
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
