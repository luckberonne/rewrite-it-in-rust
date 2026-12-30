//! `cargo riir scan` for the browser. Compiled to `wasm32-wasip1`, it reads the folder that the page
//! gives it as its first argument, held in memory, and prints as JSON the report of `scan --json`, the
//! modules to start with and the score card.
#![forbid(unsafe_code)]

use cargo_riir::card::{Card, card};
use cargo_riir::scan::{ScanOptions, scan};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(root) = std::env::args_os().nth(1) else {
        eprintln!("usage: riir-web FOLDER");
        return ExitCode::from(2);
    };
    let report = scan(Path::new(&root), &ScanOptions::default()).and_then(|report| {
        Ok(serde_json::to_string(&serde_json::json!({
            "first": report.first_targets(5),
            "card": card(&Card::of_scan(&report)),
            "report": report,
        }))?)
    });
    match report {
        Ok(report) => {
            println!("{report}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("error: {e:#}");
            ExitCode::from(2)
        }
    }
}
