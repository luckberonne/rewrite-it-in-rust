//! `cargo riir scan` for the browser. Compiled to `wasm32-wasip1`, it reads the folder that the page
//! gives it as its first argument, held in memory, and prints as JSON the report of `scan --json`, the
//! modules to start with, the plan and the score card.
#![forbid(unsafe_code)]

use cargo_riir::card::{Card, card};
use cargo_riir::plan::{self, PlanOptions};
use cargo_riir::scan::{ScanOptions, scan};
use std::path::Path;
use std::process::ExitCode;

fn main() -> ExitCode {
    let Some(root) = std::env::args_os().nth(1) else {
        eprintln!("usage: riir-web FOLDER");
        return ExitCode::from(2);
    };
    let report = match scan(Path::new(&root), &ScanOptions::default()) {
        Ok(report) => report,
        Err(e) => {
            eprintln!("error: {e:#}");
            return ExitCode::from(2);
        }
    };
    let options = PlanOptions {
        // As in the commands that the page shows: from the folder above.
        path: Path::new(&report.project),
        per_wave: 15,
        all_dirs: false,
    };
    let answer = serde_json::json!({
        "first": report.first_targets(5),
        "card": card(&Card::of_scan(&report)),
        "plan": plan::render(&report, &options),
        "report": report,
    });
    println!("{answer}");
    ExitCode::SUCCESS
}
