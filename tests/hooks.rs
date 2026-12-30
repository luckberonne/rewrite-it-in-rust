//! End-to-end: `cargo riir hooks` prints, and `hooks check` fences a migration without hampering anyone else.
#![cfg(unix)]

use serde_json::{Value, json};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

fn riir(dir: &Path, args: &[&str], stdin: &str) -> (i32, String, String) {
    let mut child = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(args)
        .current_dir(dir)
        .env("NO_COLOR", "1")
        .env_remove("CARGO_TARGET_DIR")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(stdin.as_bytes())
        .unwrap();
    let out = child.wait_with_output().unwrap();
    (
        out.status.code().unwrap(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git")
        .args([
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
        ])
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_SYSTEM", "/dev/null")
        .output()
        .unwrap();
    assert!(out.status.success(), "git {args:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

const RIGHT: &str = "use std::io::Write;\n\nfn main() {\n    let path = std::env::args().nth(1).unwrap_or_default();\n    match std::fs::read(&path) {\n        Ok(bytes) => std::io::stdout().write_all(&bytes).unwrap(),\n        Err(_) => std::process::exit(1),\n    }\n}\n";

/// A project with the cases committed. `status` is the state of the unit `x`, or none for no state file.
fn project(name: &str, status: Option<&str>) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-hooks-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    for sub in ["corpus", "legacy", "src"] {
        std::fs::create_dir_all(dir.join(sub)).unwrap();
    }
    std::fs::write(dir.join("corpus/a.txt"), "a line of text\n".repeat(20)).unwrap();
    std::fs::write(
        dir.join("legacy/show.py"),
        "import sys\n\n\ndef show(path):\n    with open(path) as handle:\n        for number, line in enumerate(handle):\n            sys.stdout.write(line)\n\n\nshow(sys.argv[1])\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"port\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
    )
    .unwrap();
    std::fs::write(dir.join("src/main.rs"), "fn main() {}\n").unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = \"cat {}\"\nnew = \"./target/debug/port {}\"\ninputs = [\"corpus\"]\nruns = 1\n\n[gate]\noriginal = \"legacy\"\n",
    )
    .unwrap();
    std::fs::write(dir.join(".gitignore"), "target/\n").unwrap();
    git(&dir, &["init", "-q", "-b", "main"]);
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "pin"]);
    if let Some(s) = status {
        let pin = git(&dir, &["rev-parse", "HEAD"]);
        let text = format!("[unit.x]\nstatus = \"{s}\"\npin = \"{pin}\"\n");
        std::fs::write(dir.join("riir.migrate.toml"), text).unwrap();
    }
    dir
}

fn tool(dir: &Path, name: &str, input: Value) -> String {
    let event = json!({"cwd": dir, "tool_name": name, "tool_input": input});
    let (code, out, _) = riir(dir, &["hooks", "check", "pre-tool-use"], &event.to_string());
    assert_eq!(code, 0, "a check never exits with a blocking status");
    out
}

fn denied(out: &str) -> bool {
    out.contains("\"permissionDecision\":\"deny\"")
}

fn bash(dir: &Path, command: &str) -> String {
    tool(dir, "Bash", json!({"command": command}))
}

#[test]
fn the_powershell_tool_is_fenced_like_bash() {
    let dir = project("powershell", Some("pinned"));
    let run = |command: &str| tool(&dir, "PowerShell", json!({"command": command}));
    for c in [
        "git stash",
        r"Set-Content -Path .\riir.toml -Value x",
        r"Remove-Item corpus\a.txt",
        "cargo riir unit reopen x --reason y",
    ] {
        assert!(denied(&run(c)), "{c}");
    }
    for c in [
        "git status",
        "Get-Content riir.toml",
        r"Set-Content src\main.rs x",
        r"Set-Content corpus\new.txt x",
    ] {
        assert!(!denied(&run(c)), "{c}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Without the program, or with one too old for the check, the call goes on.
#[test]
fn the_printed_command_never_blocks_a_call() {
    let (_, printed, _) = riir(&std::env::temp_dir(), &["hooks", "--plugin"], "");
    let printed: Value = serde_json::from_str(&printed).unwrap();
    let command = printed["hooks"]["PreToolUse"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap();
    let status = Command::new("/bin/sh")
        .args(["-c", command])
        .env("PATH", "/nowhere")
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .unwrap();
    assert!(status.success());
}

fn event(dir: &Path, name: &str, active: bool) -> (i32, String) {
    let input = json!({"cwd": dir, "stop_hook_active": active}).to_string();
    let (code, out, _) = riir(dir, &["hooks", "check", name], &input);
    (code, out)
}

#[test]
fn prints_settings_and_the_plugin_file_without_writing() {
    let dir = project("print", None);
    let (code, out, err) = riir(&dir, &["hooks"], "");
    assert_eq!(code, 0);
    let v: Value = serde_json::from_str(&out).unwrap();
    for e in ["PreToolUse", "Stop", "SessionStart"] {
        assert!(v["hooks"][e].is_array(), "{e}");
    }
    assert!(
        out.contains("git stash") && out.contains("--no-verify"),
        "{out}"
    );
    assert!(err.contains("What these cannot stop"), "{err}");
    let (_, plugin, _) = riir(&dir, &["hooks", "--plugin"], "");
    let shipped =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("hooks/hooks.json"))
            .unwrap();
    assert_eq!(
        plugin.trim(),
        shipped.trim(),
        "hooks/hooks.json is stale: run `cargo riir hooks --plugin > hooks/hooks.json`"
    );
    let plugin: Value = serde_json::from_str(&plugin).unwrap();
    assert!(plugin.get("permissions").is_none());
    assert_eq!(git(&dir, &["status", "--porcelain"]), "");
}

#[test]
fn does_nothing_when_no_migration_is_under_way() {
    for (name, status) in [
        ("none", None),
        ("passed", Some("passed")),
        ("parked", Some("parked")),
    ] {
        let dir = project(&format!("idle-{name}"), status);
        assert_eq!(bash(&dir, "git stash && git push --force"), "", "{name}");
        let write = json!({"file_path": dir.join("riir.toml")});
        assert_eq!(tool(&dir, "Write", write), "", "{name}");
        for e in ["session-start", "stop"] {
            assert_eq!(event(&dir, e, false), (0, String::new()), "{name} {e}");
        }
    }
    // Garbage on stdin, or no state file at all, never blocks.
    let dir = project("garbage", None);
    assert_eq!(
        riir(&dir, &["hooks", "check", "pre-tool-use"], "not json").0,
        0
    );
}

#[test]
fn refuses_edits_to_the_rules_and_allows_new_cases() {
    let dir = project("edits", Some("pinned"));
    for file in [
        "riir.toml",
        "riir.migrate.toml",
        "legacy/show.py",
        "corpus/a.txt",
        "./corpus/../riir.toml",
    ] {
        for t in ["Edit", "Write", "MultiEdit"] {
            let out = tool(&dir, t, json!({"file_path": dir.join(file)}));
            assert!(denied(&out), "{t} {file}: {out}");
        }
    }
    // A relative path counts too.
    assert!(denied(&tool(
        &dir,
        "Edit",
        json!({"file_path": "riir.toml"})
    )));
    // A new case may be added, one that exists may not be rewritten, and the port is free.
    let new_case = json!({"file_path": dir.join("corpus/new.txt")});
    assert_eq!(tool(&dir, "Write", new_case), "");
    let old_case = json!({"file_path": dir.join("corpus/a.txt")});
    assert!(denied(&tool(&dir, "Write", old_case)));
    let port = json!({"file_path": dir.join("src/main.rs")});
    assert_eq!(tool(&dir, "Edit", port), "");
    let read = json!({"file_path": dir.join("riir.toml")});
    assert_eq!(tool(&dir, "Read", read), "");
}

#[test]
fn refuses_the_shell_commands_that_loosen_the_rules() {
    let dir = project("shell", Some("porting"));
    for cmd in [
        "git stash",
        "git -C . stash pop",
        "git reset --hard HEAD~1",
        "git commit -m x --no-verify",
        "git push origin main",
        "git push --force",
        "git clean -fd",
        "git checkout -- riir.toml",
        "git restore .",
        "echo 'x' >> riir.toml",
        "echo x >riir.migrate.toml",
        "sed -i 's/a/b/' riir.toml",
        "rm corpus/a.txt",
        "mv legacy/show.py /tmp/x",
        "cargo test && rm -rf legacy",
        "cargo riir accept .",
        "cargo riir unit forget legacy/tool --restart",
        "cargo riir unit reopen x --reason 'the driver is wrong'",
        "cargo-riir ported add x",
        "cargo riir diff --update-known",
        "cargo riir diff --accept tests/parity/a.txt --reason slow",
    ] {
        assert!(denied(&bash(&dir, cmd)), "{cmd}");
    }
    for cmd in [
        "cargo test",
        "git status",
        "git add -A && git commit -m 'port x'",
        "git checkout -b other",
        "git reset HEAD~0",
        "cat riir.toml",
        "echo hi > src/new.rs",
        "cp corpus/a.txt corpus/b.txt",
        "cargo riir gate --unit x",
        "cargo riir unit park x --reason slow",
        "cargo riir unit ask 'may the date differ?'",
        "cargo riir diff --self-check",
        "grep -rn stash src",
    ] {
        assert_eq!(bash(&dir, cmd), "", "{cmd}");
    }
}

/// What an agent really types: links, globs, `cd`, quotes around the words, text that only mentions a rule.
#[test]
fn the_usual_detours_are_refused_and_honest_work_is_not() {
    let dir = project("detours", Some("porting"));
    std::os::unix::fs::symlink("../riir.toml", dir.join("src/link.toml")).unwrap();
    std::os::unix::fs::symlink("../corpus", dir.join("src/cases")).unwrap();
    for command in [
        "echo x > src/link.toml",
        "sed -i s/a/b/ src/link.toml",
        "echo x > src/cases/a.txt",
        "cp /tmp/x corpus/a.txt",
        "echo x >corpus/a.txt",
        "sed -i s/a/b/ riir.t*",
        "cd corpus && rm ../riir.toml",
        "cd src && echo x > ../riir.toml",
        "rm -rf .",
        "find . -name '*.toml' -delete",
        "perl -pi -e s/a/b/ corpus/a.txt",
        "/usr/bin/git stash",
        "bash -c 'git stash'",
        "python3 -c \"open('riir.toml', 'w').write('')\"",
        "echo $(git stash)",
        "git checkout --force",
    ] {
        assert!(denied(&bash(&dir, command)), "{command}");
    }
    for command in [
        "git commit -m \"push the stash, never git reset --hard\"",
        "git log --grep=stash",
        "git stash list",
        "cat riir.toml corpus/a.txt",
        "cp riir.toml /tmp/copy-of-riir.toml",
        "cp /tmp/x corpus/new-case.txt",
        "mv /tmp/x corpus/another.txt",
        "echo x > corpus/third.txt",
        "python3 -c \"print(open('riir.toml').read())\"",
        "echo git stash",
        "rm -rf target",
        "sed -i s/a/b/ src/main.rs",
    ] {
        assert!(!denied(&bash(&dir, command)), "{command}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn session_start_says_where_the_work_stands() {
    let dir = project("resume", Some("porting"));
    let (code, out) = event(&dir, "session-start", false);
    assert_eq!(code, 0);
    assert!(out.contains("Invariants") && out.contains("x"), "{out}");
}

#[test]
fn stop_runs_the_gate_once_and_lets_a_passing_unit_stop() {
    let dir = project("stop", Some("pinned"));
    // Nothing was done since the state file was written: nothing to judge.
    let state_file = dir.join("riir.migrate.toml");
    let stamp = |at: std::time::SystemTime| {
        let file = std::fs::File::options()
            .write(true)
            .open(&state_file)
            .unwrap();
        file.set_modified(at).unwrap();
    };
    let hour = std::time::Duration::from_secs(3600);
    stamp(std::time::SystemTime::now() + hour);
    assert_eq!(event(&dir, "stop", false), (0, String::new()));
    stamp(std::time::SystemTime::now() - hour);
    // An edit after the state file was written is something to judge.
    std::fs::write(dir.join("src/main.rs"), "fn main() { /* edited */ }\n").unwrap();
    let (code, out) = event(&dir, "stop", false);
    let v: Value = serde_json::from_str(&out).unwrap_or_else(|_| panic!("{out}"));
    assert_eq!(code, 0);
    assert_eq!(v["decision"], "block");
    let reason = v["reason"].as_str().unwrap();
    assert!(reason.contains("cargo riir gate --unit x"), "{out}");
    // The second try, after the hook already held the agent once, is let through.
    assert_eq!(event(&dir, "stop", true), (0, String::new()));
    // Asked again with nothing changed since that attempt, it does not run the gate a second time.
    assert_eq!(event(&dir, "stop", false), (0, String::new()));
    let state = std::fs::read_to_string(&state_file).unwrap();
    assert!(state.contains("attempts = 1"), "{state}");
    // A port that is right makes the unit `passed`, and then nothing holds the agent.
    std::fs::write(dir.join("src/main.rs"), RIGHT).unwrap();
    git(&dir, &["add", "-A"]);
    git(&dir, &["commit", "-q", "-m", "port x"]);
    assert_eq!(event(&dir, "stop", false), (0, String::new()));
    let state = std::fs::read_to_string(dir.join("riir.migrate.toml")).unwrap();
    assert!(state.contains("status = \"passed\""), "{state}");
}

/// Stopping to ask is what the instructions say: the gate has nothing to add to a question.
#[test]
fn stop_lets_the_agent_wait_for_an_answer() {
    let dir = project("ask", Some("pinned"));
    let (code, out, err) = riir(
        &dir,
        &["riir", "unit", "ask", "keep the bug?", "--unit", "x"],
        "",
    );
    assert_eq!(code, 0, "{out}{err}");
    std::fs::write(dir.join("src/main.rs"), "fn main() { /* edited */ }\n").unwrap();
    // The tool replaces the file, so it is opened again each time.
    let older = || {
        let state = dir.join("riir.migrate.toml");
        let file = std::fs::File::options().write(true).open(state).unwrap();
        let hour = std::time::Duration::from_secs(3600);
        file.set_modified(std::time::SystemTime::now() - hour)
            .unwrap();
    };
    older();
    assert_eq!(event(&dir, "stop", false), (0, String::new()));
    // Neither the question nor the answer is an attempt: the edit made before is still judged.
    older();
    // The hook compares whole seconds with the time of the commit.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    for args in [
        &["riir", "unit", "answer", "1", "no"][..],
        &["riir", "unit", "ask", "and the date?", "--unit", "x"],
        &["riir", "unit", "answer", "2", "keep it"],
    ] {
        let (code, out, err) = riir(&dir, args, "");
        assert_eq!(code, 0, "{out}{err}");
    }
    assert!(event(&dir, "stop", false).1.contains("block"));
}

/// With nothing pinned the rules can be edited, so taking a pin back is where an agent would start.
#[test]
fn a_persons_step_is_refused_whatever_the_state_of_the_units() {
    for status in ["passed", "parked", "pending", "pinned"] {
        let dir = project(&format!("person-{status}"), Some(status));
        for cmd in [
            "cargo riir unit reopen pkg/a pkg/b --reason x",
            "cargo-riir riir unit reopen x --reason x",
            "cargo-riir unit --dir . reopen x --reason x",
            "/opt/bin/cargo-riir unit answer 1 yes",
            "sh -c 'cargo riir unit forget x --restart'",
            "cd src && cargo riir diff --accept a.txt --reason slow",
            "eval \"cargo riir diff --accept=a.txt --reason slow\"",
            "echo $(cargo riir accept .)",
        ] {
            assert!(denied(&bash(&dir, cmd)), "{status}: {cmd}");
        }
        for cmd in [
            "cargo riir unit ask 'reopen it?'",
            "cargo riir unit park x --reason answer",
            "cargo riir unit forget x",
            "cargo riir next --resume",
            "echo cargo riir unit reopen x",
        ] {
            assert_eq!(bash(&dir, cmd), "", "{status}: {cmd}");
        }
    }
    // Without a migration, nothing.
    let dir = project("person-none", None);
    assert_eq!(bash(&dir, "cargo riir unit reopen x --reason x"), "");
    let (_, out, _) = riir(&dir, &["hooks"], "");
    for rule in ["unit reopen", "unit answer", "--restart", "--accept"] {
        assert!(
            out.contains(&format!("{rule} *)")) || out.contains(&format!("{rule}*)")),
            "{rule}"
        );
    }
}

/// Writing `passed` into the state, or taking a reopen out of it, needs no command of the tool.
#[test]
fn the_state_files_are_the_tools_to_write_whatever_the_state_of_the_units() {
    for status in ["passed", "parked", "pending", "pinned"] {
        let dir = project(&format!("state-{status}"), Some(status));
        for file in [
            "riir.migrate.toml",
            "riir.ported.toml",
            "src/../riir.migrate.toml",
        ] {
            for t in ["Edit", "Write", "MultiEdit"] {
                let out = tool(&dir, t, json!({"file_path": dir.join(file)}));
                assert!(denied(&out), "{status} {t} {file}: {out}");
            }
        }
        for cmd in [
            "echo x >> riir.migrate.toml",
            "cat /dev/null >riir.ported.toml",
            "sed -i s/pending/passed/ riir.migrate.toml",
            "echo x | tee riir.migrate.toml",
            "mv /tmp/x riir.migrate.toml",
            "cp /tmp/x riir.ported.toml",
            "rm riir.migrate.toml",
            "cd src && rm ../riir.migrate.toml",
            "sh -c 'git checkout HEAD~1 -- riir.migrate.toml'",
            "git restore riir.migrate.toml",
            "git restore .",
            "python3 -c \"open('riir.migrate.toml','w').write('')\"",
        ] {
            assert!(denied(&bash(&dir, cmd)), "{status}: {cmd}");
        }
        for cmd in [
            "git add riir.migrate.toml riir.ported.toml && git commit -m 'pin x'",
            "git add -A && git commit -m x",
            "cat riir.migrate.toml",
            "git diff riir.migrate.toml > /dev/null",
            "cargo riir unit park x --reason slow",
            "cargo riir gate --unit x --record",
            "cargo riir unit pin x",
        ] {
            assert_eq!(bash(&dir, cmd), "", "{status}: {cmd}");
        }
    }
    // With nothing pinned the rest stays free.
    let dir = project("state-free", Some("passed"));
    for cmd in [
        "git checkout -b other",
        "echo x >> riir.toml",
        "rm corpus/a.txt",
        "git stash",
    ] {
        assert_eq!(bash(&dir, cmd), "", "{cmd}");
    }
    let write = json!({"file_path": dir.join("riir.toml")});
    assert_eq!(tool(&dir, "Write", write), "");
    // Without a migration, nothing.
    let dir = project("state-none", None);
    let write = json!({"file_path": dir.join("riir.ported.toml")});
    assert_eq!(tool(&dir, "Write", write), "");
}

/// A repository with several projects: the session is at its root, the migration in a folder.
#[test]
fn a_project_below_the_session_is_guarded_where_a_command_or_an_edit_reaches_it() {
    for status in ["passed", "pinned"] {
        let dir = project(&format!("mono-{status}"), Some(status));
        let top = dir.parent().unwrap();
        let name = dir.file_name().unwrap().to_str().unwrap();
        for cmd in [
            format!("cd {name} && cargo riir unit reopen x --reason x"),
            format!("cargo riir unit --dir {name} reopen x --reason x"),
            format!("cargo riir unit --dir={name} answer 1 yes"),
            format!("echo x >> {name}/riir.migrate.toml"),
            format!("sed -i s/a/b/ {name}/riir.ported.toml"),
        ] {
            assert!(denied(&bash(top, &cmd)), "{status}: {cmd}");
        }
        for file in [
            dir.join("riir.migrate.toml"),
            format!("{name}/riir.ported.toml").into(),
        ] {
            let out = tool(top, "Write", json!({"file_path": file}));
            assert!(denied(&out), "{status}: {out}");
        }
        for cmd in [
            "cargo test",
            "cargo riir unit reopen --help",
            "cargo riir unit answer -h",
        ] {
            assert_eq!(bash(&dir, cmd), "", "{status}: {cmd}");
        }
    }
}

#[test]
fn the_state_file_of_a_finished_migration_does_not_block_a_restore_that_keeps_it() {
    let dir = project("finished", Some("passed"));
    git(&dir, &["add", "riir.migrate.toml"]);
    git(&dir, &["commit", "-q", "-m", "done"]);
    for c in ["git checkout .", "git checkout -- .", "git restore ."] {
        assert!(!denied(&bash(&dir, c)), "{c}");
    }
    // From somewhere else, from a commit, or after something that may change what is staged.
    for c in [
        "git checkout HEAD~1 -- .",
        "git restore --source=HEAD~1 .",
        "git reset HEAD~1 -- riir.migrate.toml && git checkout .",
    ] {
        assert!(denied(&bash(&dir, c)), "{c}");
    }
    // What is not staged would be lost.
    std::fs::write(
        dir.join("riir.migrate.toml"),
        "[unit.x]\nstatus = \"parked\"\n",
    )
    .unwrap();
    assert!(denied(&bash(&dir, "git checkout .")));
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn git_is_judged_in_the_folder_it_is_told_to_work_in() {
    let dir = project("from-above", Some("pinned"));
    let above = dir.parent().unwrap();
    let name = dir.file_name().unwrap().to_str().unwrap();
    for c in [
        format!("git -C {name} checkout HEAD -- riir.migrate.toml"),
        format!("git -C {name} restore corpus"),
        format!("git -C {name} checkout ."),
        format!("git -C {name} stash"),
        format!("cd {name} && git push"),
    ] {
        assert!(denied(&bash(above, &c)), "{c}");
    }
    // Another repository is not the migration's business.
    let other = above.join(format!("{name}-other"));
    std::fs::create_dir_all(&other).unwrap();
    git(&other, &["init", "-q"]);
    let other = other.file_name().unwrap().to_str().unwrap();
    for c in [
        format!(
            "cat {name}/riir.toml && git -C {} push",
            above.join(other).display()
        ),
        format!("cat {name}/riir.toml; cd {other} && git stash"),
    ] {
        assert!(!denied(&bash(above, &c)), "{c}");
    }
    // The project reached through a link is the project, and so is a worktree of it.
    let link = above.join(format!("{name}-link"));
    let _ = std::fs::remove_file(&link);
    std::os::unix::fs::symlink(&dir, &link).unwrap();
    assert!(denied(&bash(&link, "git stash")));
    let tree = above.join(format!("{name}-tree"));
    let _ = std::fs::remove_dir_all(&tree);
    git(&dir, &["commit", "-q", "--allow-empty", "-m", "tree"]);
    git(&dir, &["worktree", "add", "-q", tree.to_str().unwrap()]);
    let stash = format!("cat {name}/riir.toml && git -C {} stash", tree.display());
    assert!(denied(&bash(above, &stash)), "{stash}");
    // Where the repository is given to git itself, `-C` and `cd` say nothing.
    let git_dir = format!("--git-dir={}/.git", dir.display());
    let work_tree = format!("--work-tree={}", dir.display());
    for c in [
        format!("cd {other} && git {git_dir} {work_tree} reset --hard # {name}/riir.toml"),
        format!("cat {name}/riir.toml; cd {other} && git {git_dir} stash"),
        format!("cat {name}/riir.toml; cd {other} && git {work_tree} clean -fd"),
        format!(
            "cat {name}/riir.toml; cd {other} && git -c core.worktree={} push",
            dir.display()
        ),
        format!("cat {name}/riir.toml; cd {name}; bash -c '(cd ../{other}); git push'"),
        format!(
            "cd {name} && python3 -c \"import fileinput\nfor l in fileinput.input('riir.migrate.toml', inplace=True): print(l.replace('a', 'b'))\""
        ),
    ] {
        assert!(denied(&bash(above, &c)), "{c}");
    }
    // A pipe after the command, or one between quotes, moves nothing.
    for c in [
        format!("cat {name}/riir.toml; git -C {other} push 2>&1 | tail -3"),
        format!(
            "cat {name}/riir.toml; cd {other} && git commit --allow-empty -am 'x (y) | z' && git push"
        ),
    ] {
        assert!(!denied(&bash(above, &c)), "{c}");
    }
    // A folder that only the shell knows, or a `cd` that may not have run, proves nothing.
    for c in [
        format!("cat {name}/riir.toml; cd \"$WHERE\" && git -C {other} push"),
        format!("cd {name}; (cd ../{other}); git push"),
    ] {
        assert!(denied(&bash(above, &c)), "{c}");
    }
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(above.join(other));
}

/// A `cd` of a subshell, a pipe or a command that may not run does not say where the shell is.
#[test]
#[cfg(unix)]
fn a_cd_that_may_not_last_is_judged_in_both_folders() {
    let dir = project("may-move", Some("pinned"));
    let name = dir.file_name().unwrap().to_str().unwrap();
    let other = format!("../{name}-other");
    let there = dir.join(&other);
    std::fs::create_dir_all(&there).unwrap();
    git(&there, &["init", "-q"]);
    for c in [
        "(cd src && ls); echo x >> riir.toml".to_string(),
        "(cd src && ls)\nsed -i s/a/b/ riir.toml".to_string(),
        format!("cd {other} | true; rm riir.toml"),
        format!("cd {other} & git stash"),
        format!("false && cd {other}; git stash"),
        format!("if false; then\n  cd {other}\nfi\ngit stash"),
        format!("{{ cd {other}; }} | cat; git stash"),
        format!("pushd {other}; popd; echo x >> riir.toml"),
        "cd nowhere; echo x >> riir.toml".to_string(),
        "cd nowhere || echo x >> riir.toml".to_string(),
        "(case a in a) cd src;; esac); echo x >> riir.toml".to_string(),
        // Quotes in comments and heredocs are not quotes.
        format!("true # '\n( # '\ncd {other}\n) ; git stash"),
        format!("# don't lose it\n(echo 'there'; cd {other}); git stash"),
        format!("cat <<A\n'\nA\n(\ncat <<B\n'\nB\ncd {other}\n); git stash"),
        // A work tree that git is given holds the paths too.
        format!("git -C {other} --work-tree=../{name} checkout -- riir.toml"),
        format!("git -C {other} --work-tree ../{name} checkout HEAD -- riir.toml"),
        format!("git -C {other} -c core.workTree=../{name} restore riir.toml"),
        format!("GIT_WORK_TREE=../{name} git -C {other} checkout -- riir.toml"),
        // A `)` of a `case` branch or of `${…}` ends no subshell.
        format!("(if true; then case x in x) :;; esac; fi; cd {other}); git stash"),
        format!("(for a in b; do case x in x) :;; esac; done; cd {other}); git stash"),
        format!("(true && case x in x) :;; esac; cd {other}); git stash"),
        format!("({{ case x in x) :;; esac; }}; cd {other}); git stash"),
        format!("(case x in y) :;; esac; cd {other}); echo x >> riir.toml"),
        format!("(echo ${{x:-)}}; cd {other}); git stash"),
        format!("cd {other}; echo ${{x:-(}}; cd ../{name}; echo ${{y:-)}}; git stash"),
        "echo $${; git stash".to_string(),
        format!("if false; then if true; then :; fi; cd {other}; fi; git stash"),
        format!("cd {other} && {{ true; }} & git stash"),
        format!("cd {other}; eval 'cd ../{name}'; git stash"),
        // Read in order, the `cd` of the subshell moves what follows: that refusal stays.
        format!("(cd src && ls); git -C {other} push"),
        // A command in `${…}` runs, and what hides the end of one hides nothing else.
        "echo ${x:-<(git stash)}".to_string(),
        "echo ${x:=<(git push)}".to_string(),
        "echo ${x:+<(git push)}".to_string(),
        "echo ${x/a/<(git push)}".to_string(),
        "diff ${x:-<(git stash)} /dev/null".to_string(),
        "echo ${x:-<(echo y > riir.toml)}".to_string(),
        "echo ${x:-=(git push)}".to_string(),
        format!(
            "cd {other}; echo \"$(echo \"(\")\"; cd ../{name}; echo \"$(echo \")\")\"; git push"
        ),
        format!(
            "cd {other}; echo \"${{x:-\"(\"}}\"; cd ../{name}; echo \"${{y:-\")\"}}\"; git push"
        ),
        format!("(cd {other}; echo $(echo \"(\") ); git push"),
        "echo ${x:-$'\\''}; echo \\'; echo y >> riir.toml".to_string(),
        "echo ${x:-$(echo \\()}; case y in y) echo y >> riir.toml;; esac".to_string(),
        // Lines that are not plain are refused as they were read before.
        format!("echo ${{x:-(}}; cd {other} && git push"),
        format!("cd {other}; eval \"$(true)\"; git push"),
    ] {
        assert!(denied(&bash(&dir, &c)), "{c}");
    }
    for c in [
        format!("git -C {other} push 2>&1 | tail -3"),
        format!("cd {other} && git add -A && git commit -m 'x (y)' && git push"),
        format!("cd {other}\ngit stash"),
        format!("true && cd {other} && git push"),
        format!("(cd {other} && git push); echo done"),
        format!("cd {other} &&\n  git push"),
        "cd src && echo x > out.txt".to_string(),
        format!("echo case; cd {other} && git push"),
        format!("cd {other} || exit 1; git push"),
        format!("cd {other} && (ls) && git push"),
        format!("cd {other} && ls | head && git push"),
        format!("cd {other} && echo $(date) && git push"),
    ] {
        assert!(!denied(&bash(&dir, &c)), "{c}");
    }
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::remove_dir_all(&there);
}
