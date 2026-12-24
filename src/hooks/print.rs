//! The settings that `cargo riir hooks` prints.

use anyhow::Result;
use serde_json::{Value, json};
use std::process::ExitCode;

/// Runs the check if `cargo-riir` is installed, and never fails the tool call because of the check.
fn command(event: &str) -> String {
    format!(
        "command -v cargo-riir >/dev/null 2>&1 || exit 0; cargo-riir hooks check {event} || exit 0"
    )
}

fn hook(event: &str, timeout: u32) -> Value {
    json!([{
        "type": "command",
        "command": command(event),
        "timeout": timeout,
    }])
}

pub fn hooks() -> Value {
    json!({
        "PreToolUse": [{
            "matcher": "Edit|Write|MultiEdit|NotebookEdit|Bash",
            "hooks": hook("pre-tool-use", 10),
        }],
        "Stop": [{"hooks": hook("stop", 900)}],
        "SessionStart": [{"hooks": hook("session-start", 30)}],
    })
}

/// Rules that hold with no hook running: Claude Code applies them itself, and they also bind `claude -p`.
/// They hold always, so they are for the settings of the project being migrated, not for the plugin.
pub fn deny() -> Value {
    json!([
        "Bash(git stash *)",
        "Bash(git reset --hard *)",
        "Bash(git push *)",
        "Bash(git clean *)",
        "Bash(git * --no-verify*)",
        // The person's steps of a migration, as `cargo riir`, `cargo-riir` or a path to it.
        "Bash(*riir unit reopen *)",
        "Bash(*riir unit answer *)",
        "Bash(*riir unit forget * --restart*)",
        "Bash(*riir unit forget --restart*)",
        "Bash(*riir diff * --accept*)",
        "Bash(*riir diff --accept*)",
        "Bash(*riir accept *)",
        // Only the tool writes what passed and what is ported.
        "Edit(**/riir.migrate.toml)",
        "Edit(**/riir.ported.toml)",
    ])
}

const LIMITS: &str = "\
What these cannot stop (the gate is the judge, they are a fence):
  - a shell command that builds the path at run time, a script file that writes a frozen file, `xargs rm`, `git apply` or `patch`;
  - any agent or mode that does not run Claude Code's hooks (`claude --bare`, other agents, an editor);
  - a person editing the files by hand, which is allowed: the rules freeze for the agent, not for you.
The hooks act while riir.migrate.toml has a unit that is pinned or being ported. With the file and no such unit they refuse only\nthe person's steps (`unit reopen`, `unit answer`, `unit forget --restart`, `diff --accept`) and writes to\nriir.migrate.toml and riir.ported.toml; without the file, nothing.
The `permissions.deny` rules (printed without --plugin) hold in every session that reads these settings, migrating or not: put them in the settings of the project being migrated, and take them out when it is done.
`cargo riir gate --unit` compares with the pinned commit whether they ran or not.";

pub fn print(plugin: bool) -> Result<ExitCode> {
    let doc = if plugin {
        json!({"description": "Keep the rules of a cargo-riir migration while a unit is pinned", "hooks": hooks()})
    } else {
        json!({"permissions": {"deny": deny()}, "hooks": hooks()})
    };
    println!("{}", serde_json::to_string_pretty(&doc)?);
    eprintln!("{LIMITS}");
    Ok(ExitCode::SUCCESS)
}
