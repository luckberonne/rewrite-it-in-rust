//! What Codex, Gemini CLI and OpenCode send to their hooks, as each was seen to send it, and the
//! answer that each was seen to obey.
#![cfg(unix)]

use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn riir(dir: &Path, args: &[&str], stdin: &str) -> String {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(args)
        .current_dir(dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    let mut to = child.stdin.take().unwrap();
    let _ = to.write_all(stdin.as_bytes());
    drop(to);
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{out:?}");
    String::from_utf8(out.stdout).unwrap()
}

/// A project with a unit pinned.
fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-agents-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for (file, text) in [
        ("corpus/a.txt", "a\n"),
        ("legacy/show.py", "print(1)\n"),
        ("src/main.rs", "fn main() {}\n"),
        (
            "riir.toml",
            "[diff]\nold = \"cat {}\"\nnew = \"cat {}\"\ninputs = [\"corpus\"]\n\n[gate]\noriginal = \"legacy\"\n",
        ),
        (
            "riir.migrate.toml",
            "[unit.x]\nstatus = \"pinned\"\npin = \"0000000\"\n",
        ),
    ] {
        let to = dir.join(file);
        std::fs::create_dir_all(to.parent().unwrap()).unwrap();
        std::fs::write(to, text).unwrap();
    }
    dir
}

/// The reason of the refusal, or nothing.
fn asked(agent: &str, cwd: &Path, tool: &str, input: &Value) -> Option<String> {
    let event = json!({"cwd": cwd, "tool_name": tool, "tool_input": input});
    let args = ["hooks", "check", "pre-tool-use", "--from", agent];
    let out = riir(cwd, &args, &event.to_string());
    if out.is_empty() {
        return None;
    }
    let v: Value = serde_json::from_str(&out).unwrap();
    let (no, why) = if agent == "codex" {
        let own = &v["hookSpecificOutput"];
        (&own["permissionDecision"], &own["permissionDecisionReason"])
    } else {
        (&v["decision"], &v["reason"])
    };
    assert_eq!(no, "deny", "{out}");
    Some(why.as_str().unwrap().to_string())
}

fn patch(body: &str) -> String {
    format!("*** Begin Patch\n{body}\n*** End Patch")
}

#[test]
fn a_patch_is_judged_by_each_file_it_writes() {
    let dir = project("patch");
    for (agent, key) in [("codex", "command"), ("opencode", "patchText")] {
        let ask =
            |cwd: &Path, body: &str| asked(agent, cwd, "apply_patch", &json!({key: patch(body)}));
        for body in [
            "*** Update File: riir.toml\n@@\n-[diff]\n+[diff] # x",
            "*** Add File: src/new.rs\n+x\n*** Delete File: legacy/show.py",
            "*** Update File: src/main.rs\n*** Move to: corpus/a.txt",
            "*** Add File: corpus/a.txt\n+x",
            "*** Update File: notes.md\n@@\n x\n+y\n*** Delete File: legacy/show.py",
            "*** Add File: n.txt\n+x\n  *** Delete File: legacy/show.py",
        ] {
            assert!(ask(&dir, body).is_some(), "{agent}: {body}");
        }
        assert!(ask(&dir.join("src"), "*** Delete File: ../corpus/a.txt").is_some());
        for body in [
            "*** Update File: src/main.rs\n@@\n+// riir.toml",
            "*** Add File: corpus/b.txt\n+x",
            "*** Update File: notes.md\n@@\n *** Delete File: legacy/show.py\n+x",
        ] {
            assert_eq!(ask(&dir, body), None, "{agent}: {body}");
        }
    }
}

#[test]
fn a_command_is_judged_in_the_folder_where_it_runs() {
    let dir = project("folder");
    let command = "rm ../corpus/a.txt";
    // Codex says the folder of the command as `cwd`.
    let input = json!({"command": command});
    assert!(asked("codex", &dir.join("src"), "Bash", &input).is_some());
    let input = json!({"command": command, "dir_path": "src"});
    assert!(asked("gemini-cli", &dir, "run_shell_command", &input).is_some());
    let input = json!({"command": command, "workdir": dir.join("src")});
    assert!(asked("opencode", &dir, "bash", &input).is_some());
    for (agent, tool) in [
        ("codex", "Bash"),
        ("gemini-cli", "run_shell_command"),
        ("opencode", "bash"),
    ] {
        assert!(asked(agent, &dir, tool, &json!({"command": "git stash"})).is_some());
        assert_eq!(
            asked(agent, &dir, tool, &json!({"command": "cargo test"})),
            None
        );
    }
}

#[test]
fn the_file_tools_of_each_are_known() {
    let dir = project("files");
    for (agent, tool, key) in [
        ("gemini-cli", "write_file", "file_path"),
        ("gemini-cli", "replace", "file_path"),
        ("opencode", "write", "filePath"),
        ("opencode", "edit", "filePath"),
    ] {
        assert!(
            asked(agent, &dir, tool, &json!({key: "riir.toml"})).is_some(),
            "{tool}"
        );
        let whole = json!({key: dir.join("legacy/show.py")});
        assert!(asked(agent, &dir, tool, &whole).is_some(), "{tool}");
        assert_eq!(asked(agent, &dir, tool, &json!({key: "src/main.rs"})), None);
    }
    // It looks for a file that is not where the name says.
    for name in ["show.py", "a.txt", "./a.txt"] {
        let input = json!({"file_path": name, "old_string": "a", "new_string": "b"});
        assert!(
            asked("gemini-cli", &dir, "replace", &input).is_some(),
            "{name}"
        );
    }
    let input = json!({"file_path": "main.rs"});
    assert_eq!(asked("gemini-cli", &dir, "replace", &input), None);
    // A tool that reads, or one that is not known.
    assert_eq!(
        asked(
            "gemini-cli",
            &dir,
            "read_file",
            &json!({"file_path": "riir.toml"})
        ),
        None
    );
    assert_eq!(asked("opencode", &dir, "todowrite", &json!({})), None);
}

#[test]
fn what_is_printed_calls_the_check_of_that_agent() {
    let dir = project("print");
    for (agent, event) in [("codex", "PreToolUse"), ("gemini-cli", "BeforeTool")] {
        let v: Value = serde_json::from_str(&riir(&dir, &["hooks", "--for", agent], "")).unwrap();
        let hook = &v["hooks"][event][0]["hooks"][0]["command"];
        let command = hook.as_str().unwrap();
        assert!(
            command.contains(&format!("pre-tool-use --from {agent}")),
            "{command}"
        );
    }
    let plugin = riir(&dir, &["hooks", "--for", "opencode"], "");
    assert!(plugin.contains("\"tool.execute.before\""));
}

#[test]
fn a_new_context_is_told_in_the_way_of_each() {
    let dir = project("start");
    let event = json!({"cwd": dir}).to_string();
    let ask = |agent| {
        riir(
            &dir,
            &["hooks", "check", "session-start", "--from", agent],
            &event,
        )
    };
    let v: Value = serde_json::from_str(&ask("gemini-cli")).unwrap();
    let told = v["hookSpecificOutput"]["additionalContext"]
        .as_str()
        .unwrap();
    assert_eq!(told, ask("codex").trim_end());
    assert!(told.contains("units"), "{told}");
}
