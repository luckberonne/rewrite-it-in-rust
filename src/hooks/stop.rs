//! `Stop`: the agent is about to stop with a unit pinned or half ported. Judge it once.

use anyhow::{Context, Result};
use serde_json::{Value, json};
use std::path::Path;
use std::process::Command;

/// Lines of the gate's report to hand back: its verdict and the reasons come last.
const TAIL: usize = 30;

pub fn stop(input: &Value, root: &Path, units: &[String]) -> Result<Option<Value>> {
    // Claude Code sets this when it is already continuing because of a stop hook: say nothing, or it
    // would never stop. It also lets the agent stop to ask the person a question on the second try.
    if input["stop_hook_active"].as_bool().unwrap_or(false) {
        return Ok(None);
    }
    let [id] = units else {
        return Ok(None);
    };
    let exe = std::env::current_exe().context("cannot find cargo-riir")?;
    let out = Command::new(exe)
        .args(["gate", "--unit", id])
        .arg(root)
        .env("NO_COLOR", "1")
        .output()
        .context("cannot run the gate")?;
    match out.status.code() {
        // Passed, or could not judge (no contract, no git): the gate has nothing to hold the agent to.
        Some(0 | 2) | None => Ok(None),
        Some(_) => {
            let text = String::from_utf8_lossy(&out.stdout);
            let lines: Vec<&str> = text.lines().collect();
            let tail = lines[lines.len().saturating_sub(TAIL)..].join("\n");
            Ok(Some(json!({
                "decision": "block",
                "reason": format!(
                    "{id} is not done: `cargo riir gate --unit {id}` fails.\n{tail}\nFix it from the reasons above and run the gate again. If you must stop to ask the person (a difference to accept, a crate to choose), say so and stop again."
                ),
            })))
        }
    }
}
