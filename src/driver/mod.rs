//! `cargo riir driver`: a program that calls one function of a library, for `old` and `new`.
//!
//! A library has no command to run, and a driver written by hand for each side is a second port that
//! nobody checks. Those of Python and JavaScript are the same file on both sides, so what they drop,
//! they drop in public: a value that they cannot show in full stops them. The one of Rust writes the
//! same text, for a port that the original's language does not load. With them, `diff`, `--fuzz`,
//! `--grow` and `gate` work on functions as they do on programs.

use clap::ValueEnum;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Language {
    Python,
    #[value(
        name = "javascript",
        alias = "js",
        alias = "typescript",
        alias = "node"
    )]
    JavaScript,
    /// For a port that the original's language does not load, next to the driver of the original.
    Rust,
}

impl Language {
    pub fn source(self) -> &'static str {
        match self {
            Language::Python => include_str!("riir_call.py"),
            Language::JavaScript => include_str!("riir_call.mjs"),
            Language::Rust => include_str!("riir_call.rs"),
        }
    }

    fn file(self) -> &'static str {
        match self {
            Language::Python => "riir_call.py",
            Language::JavaScript => "riir_call.mjs",
            Language::Rust => "riir_call.rs",
        }
    }
}

/// The driver on stdout, and what to do with it on stderr.
pub fn print(language: Language) {
    print!("{}", language.source());
    eprintln!(
        "Save it in the project, such as drivers/{}, and commit it before pinning a unit: the top of the file shows the riir.toml.",
        language.file()
    );
}
