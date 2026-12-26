//! How each agent names its tools, and how it wants to be told no.
//!
//! The checks speak in the terms of Claude Code (`Edit`, `Write`, `Bash`). The names here were read
//! from what each agent sends to its hooks; `tests/hooks_agents.rs` has it.

use clap::ValueEnum;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// The agents whose hooks were seen to stop a change.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum Agent {
    #[default]
    ClaudeCode,
    Codex,
    GeminiCli,
    Opencode,
}

impl Agent {
    /// The calls in what the hook was sent, in the terms of the checks, each with its folder.
    pub(super) fn calls(self, input: &Value, cwd: &Path) -> Vec<(Value, PathBuf)> {
        let args = &input["tool_input"];
        let text = |key: &str| args[key].as_str();
        let tool = input["tool_name"].as_str().unwrap_or_default();
        let shell = |folder: &str| {
            let cwd = text(folder).map_or(cwd.to_path_buf(), |dir| cwd.join(dir));
            let command = json!({"command": text("command").unwrap_or_default()});
            vec![(call("Bash", command), cwd)]
        };
        let file = |tool: &str, key: &str| match text(key) {
            Some(path) => vec![(call(tool, json!({"file_path": path})), cwd.to_path_buf())],
            None => Vec::new(),
        };
        let patch = |key: &str| {
            let all = patched(text(key).unwrap_or_default());
            all.map(|c| (c, cwd.to_path_buf())).collect()
        };
        match (self, tool) {
            // The folder of the session is already the one of the command.
            (Self::ClaudeCode, _) | (Self::Codex, "Bash") => {
                vec![(input.clone(), cwd.to_path_buf())]
            }
            (Self::Codex, "apply_patch") => patch("command"),
            (Self::GeminiCli, "run_shell_command") => shell("dir_path"),
            (Self::GeminiCli, "write_file") => file("Write", "file_path"),
            (Self::GeminiCli, "replace") => file("Edit", "file_path"),
            (Self::Opencode, "bash") => shell("workdir"),
            (Self::Opencode, "write") => file("Write", "filePath"),
            (Self::Opencode, "edit") => file("Edit", "filePath"),
            (Self::Opencode, "apply_patch") => patch("patchText"),
            _ => Vec::new(),
        }
    }

    pub(super) fn deny(self, reason: &str) -> Value {
        match self {
            Self::ClaudeCode | Self::Codex => json!({"hookSpecificOutput": {
                "hookEventName": "PreToolUse",
                "permissionDecision": "deny",
                "permissionDecisionReason": reason,
            }}),
            Self::GeminiCli | Self::Opencode => json!({"decision": "deny", "reason": reason}),
        }
    }

    /// Where the work stands, for a new context.
    pub(super) fn context(self, text: String) -> String {
        match self {
            Self::GeminiCli => json!({"hookSpecificOutput": {
                "hookEventName": "SessionStart",
                "additionalContext": text,
            }})
            .to_string(),
            _ => text,
        }
    }
}

fn call(tool: &str, args: Value) -> Value {
    json!({"tool_name": tool, "tool_input": args})
}

/// The files that a patch in the format of `apply_patch` writes. One it moves is written in both places.
fn patched(patch: &str) -> impl Iterator<Item = Value> + '_ {
    patch.lines().filter_map(|line| {
        let line = line.trim();
        let kinds = [
            ("*** Add File:", "Write"),
            ("*** Move to:", "Write"),
            ("*** Update File:", "Edit"),
            ("*** Delete File:", "Edit"),
        ];
        kinds.iter().find_map(|(start, tool)| {
            let path = line.strip_prefix(start)?.trim();
            Some(call(tool, json!({"file_path": path})))
        })
    })
}
