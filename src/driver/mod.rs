//! `cargo riir driver`: a program that calls one function of a library, for `old` and `new`.
//!
//! A library has no command to run, and a driver written by hand for each side is a second port that
//! nobody checks. This one is the same file on both sides, so what it drops, it drops in public: a
//! value that it cannot show in full stops it. With it, `diff`, `--fuzz`, `--grow` and `gate` work
//! on functions as they do on programs.

use clap::ValueEnum;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Language {
    Python,
}

impl Language {
    pub fn source(self) -> &'static str {
        match self {
            Language::Python => include_str!("riir_call.py"),
        }
    }
}

/// The driver on stdout, and what to do with it on stderr.
pub fn print(language: Language) {
    print!("{}", language.source());
    eprintln!(
        "Save it in the project, such as drivers/riir_call.py, and commit it before pinning a unit: the top of the file shows the riir.toml."
    );
}
