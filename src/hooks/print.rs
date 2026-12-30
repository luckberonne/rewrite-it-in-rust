//! The settings that `cargo riir hooks` prints.

use super::Agent;
use anyhow::{Result, bail};
use serde_json::{Value, json};
use std::process::ExitCode;

/// Never fails the tool call because of the check, nor where `cargo-riir` is not installed. `sh` and
/// PowerShell both read it: without Git Bash, Windows runs the hooks in PowerShell, and there one that
/// fails blocks every call. PowerShell 5.1 has no `||`.
fn command(event: &str) -> String {
    format!("cargo-riir hooks check {event}; exit 0")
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
            "matcher": "Edit|Write|MultiEdit|NotebookEdit|Bash|PowerShell",
            "hooks": hook("pre-tool-use", 10),
        }],
        "Stop": [{"hooks": hook("stop", 900)}],
        "SessionStart": [{"hooks": hook("session-start", 30)}],
    })
}

/// How the program is written when it is run. A rule that starts with `*` would also stop a
/// commit message or a search that has the words of a step.
const PROGRAM: &[&str] = &[
    "cargo riir",
    "cargo +* riir",
    "cargo-riir",
    "cargo-riir riir",
    "*/cargo-riir",
    "*/cargo-riir riir",
];

/// The person's steps of a migration.
const STEPS: &[&str] = &[
    "unit reopen *",
    "unit answer *",
    "unit forget * --restart*",
    "unit forget --restart*",
    "diff * --accept*",
    "diff --accept*",
    "accept *",
];

/// Rules that hold with no hook running: Claude Code applies them itself, and they also bind `claude -p`.
/// They hold always, so they are for the settings of the project being migrated, not for the plugin.
pub fn deny() -> Value {
    let mut commands: Vec<String> = [
        "git stash *",
        "git reset --hard *",
        "git push *",
        "git clean *",
        "git * --no-verify*",
    ]
    .map(String::from)
    .into();
    for step in STEPS {
        commands.extend(PROGRAM.iter().map(|p| format!("{p} {step}")));
    }
    // A rule for one shell says nothing of the other.
    let mut rules: Vec<String> = ["Bash", "PowerShell"]
        .iter()
        .flat_map(|shell| commands.iter().map(move |c| format!("{shell}({c})")))
        .collect();
    // Only the tool writes what passed and what is ported.
    for file in ["riir.migrate.toml", "riir.ported.toml"] {
        rules.push(format!("Edit(**/{file})"));
    }
    json!(rules)
}

/// `hooks` of Codex, which has the shape of Claude Code's.
fn codex() -> Value {
    let run = |event: &str, timeout: u32| {
        json!([{
            "type": "command",
            "command": command(&format!("{event} --from codex")),
            "timeout": timeout,
        }])
    };
    json!({"hooks": {
        "PreToolUse": [{"matcher": "Bash|apply_patch", "hooks": run("pre-tool-use", 10)}],
        "Stop": [{"hooks": run("stop", 900)}],
        "SessionStart": [{"hooks": run("session-start", 30)}],
    }})
}

/// Its times are in milliseconds.
fn gemini() -> Value {
    let run = |event: &str, timeout: u32| {
        json!([{
            "type": "command",
            "name": format!("cargo riir {event}"),
            "command": command(&format!("{event} --from gemini-cli")),
            "timeout": timeout,
        }])
    };
    json!({"hooks": {
        "BeforeTool": [{
            "matcher": "run_shell_command|write_file|replace",
            "hooks": run("pre-tool-use", 10_000),
        }],
        "AfterAgent": [{"hooks": run("stop", 900_000)}],
        "SessionStart": [{"hooks": run("session-start", 30_000)}],
    }})
}

const OPENCODE: &str = include_str!("opencode.js");

const OTHERS: &str = "\
What these cannot stop (the gate is the judge, they are a fence):
  - a shell command that builds the path at run time, a script file that writes a frozen file, `xargs rm`, `git apply` or `patch`;
  - what is typed into a shell that is already open, a tool of an MCP server, or a mode of the agent that runs no hooks;
  - a person editing the files by hand, which is allowed: the rules freeze for the agent, not for you.
They act where there is a riir.migrate.toml, and need `cargo-riir` on the PATH: without it nothing is refused.
`cargo riir gate --unit` compares with the pinned commit whether they ran or not.";

const LIMITS: &str = "\
What these cannot stop (the gate is the judge, they are a fence):
  - a shell command that builds the path at run time, a script file that writes a frozen file, `xargs rm`, `git apply` or `patch`;
  - any agent or mode that does not run Claude Code's hooks (`claude --bare`, other agents, an editor);
  - a person editing the files by hand, which is allowed: the rules freeze for the agent, not for you.
The hooks act while riir.migrate.toml has a unit that is pinned or being ported. With the file and no such unit they refuse only\nthe person's steps (`unit reopen`, `unit answer`, `unit forget --restart`, `diff --accept`) and writes to\nriir.migrate.toml and riir.ported.toml; without the file, nothing.
The `permissions.deny` rules (printed without --plugin) hold in every session that reads these settings, migrating or not: put them in the settings of the project being migrated, and take them out when it is done.\nThey match a command as it is usually written; the hooks also read what a shell is given with `-c`.
`cargo riir gate --unit` compares with the pinned commit whether they ran or not.";

pub fn print(plugin: bool, agent: Agent) -> Result<ExitCode> {
    if plugin && agent != Agent::ClaudeCode {
        bail!("--plugin is for Claude Code: the other agents have no plugin of this repository");
    }
    let (text, place) = match agent {
        Agent::ClaudeCode => return claude_code(plugin),
        Agent::Codex => (
            serde_json::to_string_pretty(&codex())?,
            "Put it in .codex/hooks.json of the project, and accept it once with /hooks: until then Codex skips it.",
        ),
        Agent::GeminiCli => (
            serde_json::to_string_pretty(&gemini())?,
            "Put it in .gemini/settings.json of the project, next to what is there. The folder must be trusted, and the agent started in it: from a subfolder it does not read them.",
        ),
        Agent::Opencode => (
            OPENCODE.trim_end().to_string(),
            "Put it in .opencode/plugins/riir.js of the project (OpenCode 1). It refuses changes: it does not run the gate when the agent stops, nor print `next --resume`.",
        ),
    };
    println!("{text}");
    eprintln!("{place}\n{OTHERS}");
    Ok(ExitCode::SUCCESS)
}

fn claude_code(plugin: bool) -> Result<ExitCode> {
    let doc = if plugin {
        json!({"description": "Keep the rules of a cargo-riir migration while a unit is pinned", "hooks": hooks()})
    } else {
        json!({"permissions": {"deny": deny()}, "hooks": hooks()})
    };
    println!("{}", serde_json::to_string_pretty(&doc)?);
    eprintln!("{LIMITS}");
    Ok(ExitCode::SUCCESS)
}
