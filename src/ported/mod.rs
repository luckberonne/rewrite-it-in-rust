//! `cargo riir ported`: remember which original files each Rust unit was ported from, and
//! `cargo riir status --drift`: tell when one of them changed since.
//!
//! A port lasts months and the original keeps moving. The hash of every original is taken when
//! the unit is declared ported, with the same SHA-256 the recorded runs use for `old_sources`.

mod drift;
mod store;

use crate::ui::{bold, dim, green, orange, red, yellow};
use anyhow::{Result, bail};
use clap::Subcommand;
use drift::{Report, State, UnitState};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
pub use store::{FILE, Ported, Unit};
use store::{relative, relative_or_typed};

#[derive(Debug, Subcommand)]
pub enum Action {
    /// Record that a Rust file or module was ported from these original files, as they are now.
    /// Adding the same --to again replaces its entry: do it after porting a change of the original.
    Add {
        /// Original files, with their path from the project (not directories: list their files).
        #[arg(required = true)]
        originals: Vec<PathBuf>,
        /// The Rust file or module that replaces them.
        #[arg(long, value_name = "RUST_PATH")]
        to: PathBuf,
    },
    /// The ported units, and whether each original is as it was.
    List {
        #[arg(long)]
        json: bool,
    },
    /// Forget a unit, by its Rust path (as `ported list` shows it).
    Remove {
        #[arg(value_name = "RUST_PATH")]
        to: PathBuf,
    },
}

pub fn run(dir: &Path, action: Action) -> Result<ExitCode> {
    match action {
        Action::Add { originals, to } => add(dir, &originals, &to)?,
        Action::Remove { to } => remove(dir, &to)?,
        Action::List { json } => {
            let ported = Ported::load(dir)?;
            let report = drift::check(dir, &ported);
            if json {
                println!("{}", serde_json::to_string_pretty(&report)?);
            } else if report.units.is_empty() {
                println!(
                    "No ported units in {}: `cargo riir ported add <original files> --to <rust path>`.",
                    dir.join(FILE).display()
                );
            } else {
                print_report(&report, false);
            }
        }
    }
    Ok(ExitCode::SUCCESS)
}

fn add(dir: &Path, originals: &[PathBuf], to: &Path) -> Result<()> {
    let (rust, count, replaced) = register(dir, originals, to)?;
    let verb = if replaced { "Updated" } else { "Added" };
    println!("{verb} {rust}: {count} original file(s) recorded in {FILE}");
    Ok(())
}

/// Write the unit to `riir.ported.toml` without saying so: its Rust path, how many original
/// files it has, and whether it replaced an entry. `cargo riir gate --record` also uses it.
pub(crate) fn register(
    dir: &Path,
    originals: &[PathBuf],
    to: &Path,
) -> Result<(String, usize, bool)> {
    let rust = relative(dir, to)?;
    let mut files = std::collections::BTreeMap::new();
    for original in originals {
        let path = relative(dir, original)?;
        if original.is_dir() {
            bail!("{path} is a directory: name the files of the original, one by one (`{path}/*`)");
        }
        let data =
            std::fs::read(original).map_err(|e| anyhow::anyhow!("cannot read {path}: {e}"))?;
        files.insert(path, crate::sha256::sha256(&data));
    }
    let count = files.len();
    let mut ported = Ported::load(dir)?;
    let replaced = ported.put(Unit {
        rust: rust.clone(),
        originals: files,
    });
    ported.save(dir)?;
    Ok((rust, count, replaced))
}

fn remove(dir: &Path, to: &Path) -> Result<()> {
    let rust = relative_or_typed(dir, to);
    let mut ported = Ported::load(dir)?;
    if !ported.remove(&rust) {
        let known: Vec<_> = ported.units.iter().map(|u| u.rust.as_str()).collect();
        bail!(
            "no unit ported to `{rust}` in {FILE} (there are: {})",
            known.join(", ")
        );
    }
    ported.save(dir)?;
    println!("Removed {rust} from {FILE}");
    Ok(())
}

/// The originals of the units that are ported and still as they were (relative to the project,
/// with `/`): what `plan` shows as done. A file that cannot be read counts as nothing ported, so
/// the plan never claims more than the check would.
pub fn finished(path: &Path) -> HashSet<String> {
    let dir = project_dir(path);
    let Ok(ported) = Ported::load(dir) else {
        return HashSet::new();
    };
    drift::check(dir, &ported)
        .units
        .into_iter()
        .filter(|u| !u.needs_review())
        .flat_map(|u| u.originals.into_iter().map(|f| f.path))
        .collect()
}

/// The folder that has `riir.ported.toml`: the path itself, or the one that holds it.
fn project_dir(path: &Path) -> &Path {
    let dir = if path.is_file() {
        path.parent().unwrap_or(Path::new("."))
    } else {
        path
    };
    if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    }
}

/// `cargo riir status --drift`. Exit 0 when every original is as it was, 1 when one changed or is
/// gone, 2 when nothing is registered (a check that checks nothing must not pass).
pub fn status(path: &Path, json: bool) -> Result<ExitCode> {
    let dir = project_dir(path);
    let ported = Ported::load(dir)?;
    if ported.units.is_empty() {
        bail!(
            "nothing to check: no ported units in {}. Declare one with `cargo riir ported add <original files> --to <rust path>`",
            dir.join(FILE).display()
        );
    }
    let report = drift::check(dir, &ported);
    if json {
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print_report(&report, true);
    }
    Ok(if report.holds {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    })
}

fn print_report(report: &Report, with_next: bool) {
    println!("{}", orange("🦀 cargo riir ported"));
    println!();
    for unit in &report.units {
        print_unit(unit);
    }
    if with_next && !report.holds {
        println!();
        println!("{}", bold("What to do"));
        println!(
            "  Port the change into the Rust side listed above, then record the original as it is now:"
        );
        for unit in report.units.iter().filter(|u| u.needs_review()) {
            if unit.rust_missing {
                println!(
                    "    cargo riir ported remove {}   {}",
                    unit.rust,
                    dim("(then add it under its new path)")
                );
            } else {
                // A file that is gone cannot be added again: name only the ones that are there.
                let files: Vec<&str> = unit
                    .originals
                    .iter()
                    .filter(|f| f.state != State::Missing)
                    .map(|f| f.path.as_str())
                    .collect();
                if files.is_empty() {
                    // Renamed in git is the usual reason: the unit is not gone, its original moved.
                    println!(
                        "    cargo riir ported add <new path of the original> --to {}   {}",
                        unit.rust,
                        dim("(every original moved; if they were deleted: `ported remove`)")
                    );
                } else {
                    println!(
                        "    cargo riir ported add {} --to {}",
                        files.join(" "),
                        unit.rust
                    );
                }
            }
        }
        println!(
            "  A file that moved or is gone is left out above: name its new path in `ported add` too."
        );
    }
}

fn print_unit(unit: &UnitState) {
    let mark = if unit.needs_review() {
        red("✗")
    } else {
        green("✓")
    };
    println!("  {mark} {}", bold(&unit.rust));
    if unit.rust_missing {
        println!(
            "      {} the Rust side is not there: moved or deleted",
            red("missing")
        );
    } else if unit.needs_review() {
        println!(
            "      {}",
            dim("review this Rust side against the original changes below")
        );
    }
    for file in &unit.originals {
        let (word, note) = match file.state {
            State::Same => (green("same   "), String::new()),
            State::LineEndings => (
                yellow("eol    "),
                dim(" (only the line endings differ: not a change)"),
            ),
            State::Changed => (red("changed"), String::new()),
            State::Missing => (red("missing"), dim(" (moved, renamed or deleted)")),
        };
        println!("      {word} {}{note}", file.path);
    }
}
