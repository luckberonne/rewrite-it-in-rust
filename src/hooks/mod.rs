//! `cargo riir hooks`: the rules of a migration, as settings of the agent, and the checks they run.
//!
//! `hooks` only prints. The hooks it prints call `hooks check <event>`, which reads what the agent
//! sends on stdin and answers in JSON with exit 0. Every failure of the check itself (an old binary
//! that does not know the subcommand, a damaged state file) must let the work go on, because exit 2
//! blocks a tool call: so a deliberate block is a JSON answer, never an exit code, and the printed
//! command turns any other failure into exit 0. A hook that hampered someone who is not migrating
//! would be worse than none: `check` does nothing without a `riir.migrate.toml`, and while none of
//! its units is pinned or being ported it refuses only the steps that are a person's and writes to the
//! files that only the tool writes.
//!
//! These are a fence, not a judge. The gate compares with the pinned commit and decides.

mod dialect;
mod guarded;
mod plain;
mod powershell;
mod print;
mod repo;
mod script;
mod shell;
mod stop;
#[cfg(test)]
mod tests;
pub(crate) mod words;

pub use dialect::Agent;
pub use print::print;

use anyhow::Result;
use clap::{Subcommand, ValueEnum};
use serde_json::Value;
use std::collections::BTreeSet;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum Event {
    /// Before a tool runs: refuse what would loosen the rules.
    PreToolUse,
    /// Before the agent stops: judge the unit in progress once.
    Stop,
    /// A new, resumed or compacted context: say where the work stands.
    SessionStart,
}

#[derive(Debug, Subcommand)]
pub enum Action {
    /// What the agent runs. Reads the hook's JSON on stdin; prints its answer; always exits 0.
    Check {
        event: Event,
        /// The agent that sends it.
        #[arg(long, value_enum, default_value_t)]
        from: Agent,
    },
}

/// The folder with `riir.migrate.toml`, looking up from `start`.
fn project_of(start: &Path) -> Option<PathBuf> {
    start
        .ancestors()
        .find(|d| d.join(crate::next::FILE).is_file())
        .map(Path::to_path_buf)
}

/// The units that freeze the rules: cases committed, port not yet judged good.
fn active_units(root: &Path) -> Vec<String> {
    crate::next::in_flight(root)
}

pub fn check(event: Event, from: Agent) -> ExitCode {
    let mut raw = String::new();
    let _ = std::io::stdin().read_to_string(&mut raw);
    match answer(event, from, &raw) {
        Ok(Some(text)) => println!("{text}"),
        Ok(None) => {}
        Err(e) => eprintln!("riir hooks: {e:#}; not blocking"),
    }
    ExitCode::SUCCESS
}

fn answer(event: Event, from: Agent, raw: &str) -> Result<Option<String>> {
    let input: Value = serde_json::from_str(raw).unwrap_or(Value::Null);
    let cwd = input["cwd"]
        .as_str()
        .map(PathBuf::from)
        .or_else(|| std::env::current_dir().ok())
        .unwrap_or_default();
    if matches!(event, Event::PreToolUse) {
        let calls = from.calls(&input, &cwd);
        let no = calls
            .iter()
            .find_map(|(input, cwd)| pre_tool_use(input, cwd));
        return Ok(no.map(|reason| from.deny(&reason).to_string()));
    }
    let Some(root) = project_of(&cwd) else {
        return Ok(None);
    };
    let units = active_units(&root);
    if units.is_empty() {
        return Ok(None);
    }
    match event {
        Event::PreToolUse => Ok(None),
        Event::Stop => Ok(stop::stop(&input, &root, &units)?.map(|v| v.to_string())),
        Event::SessionStart => {
            // The agent adds what this hook prints to the context.
            let text = crate::next::resume_text(&root).ok();
            Ok(text.map(|t| from.context(t.trim_end().to_string())))
        }
    }
}

/// Why the call must not run: every project it reaches has its say.
fn pre_tool_use(input: &Value, cwd: &Path) -> Option<String> {
    let places = guarded::reaches(input, cwd);
    let roots: BTreeSet<PathBuf> = places.iter().filter_map(|p| project_of(p)).collect();
    roots.into_iter().find_map(|root| {
        // Nothing is frozen with no unit in progress, but an agent that takes a pin back or
        // writes the state now could change the rules before it pins again.
        if active_units(&root).is_empty() {
            guarded::idle(input, &root, cwd)
        } else {
            guarded::pre_tool_use(input, &root, cwd)
        }
    })
}
