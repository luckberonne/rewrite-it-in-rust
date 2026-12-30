//! `diff` runs its commands through cmd on Windows, which has its own quoting rules.
#![cfg(windows)]

use std::process::Command;

const RUN: &str = r#"{"time":0,"commit":null,"total":1,"matched":1,"accepted":0,"failed":0,"speedup":null,"speed":null}"#;

/// `type` is part of cmd; cargo-riir parses its own command line like any other program. Both must
/// get the path of the input as it is, and run in the contract's directory.
#[test]
fn programs_get_the_input_path_unmangled() {
    let exe = env!("CARGO_BIN_EXE_cargo-riir");
    let dir = std::env::temp_dir().join(format!("riir & cmd {}", std::process::id()));
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a & b.jsonl"), RUN).unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        format!(
            "[diff]\nold = 'type {{}}'\nnew = '\"{exe}\" status --json {{}}'\ninputs = ['corpus']\nruns = 1\n"
        ),
    )
    .unwrap();
    let diff = |args: &[&str]| -> serde_json::Value {
        let out = Command::new(exe)
            .args(["diff", "--json"])
            .args(args)
            .current_dir(&dir)
            .output()
            .unwrap();
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
    };

    // Each program read the file: one prints it, the other prints it formatted.
    let report = diff(&[]);
    let first = &report["cases"][0]["first_diff"];
    assert_eq!(first["old"], RUN, "{report}");
    assert_eq!(first["new"], "[", "{report}");

    let same = format!("\"{exe}\" status --json {{}}");
    let report = diff(&["--old", &same]);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(report["matched"], 1, "{report}");
    assert_eq!(report["nothing_compared"], false, "{report}");
}

/// Windows programs need a few variables of the machine to start at all.
#[test]
fn a_clean_environment_still_starts_programs() {
    let exe = env!("CARGO_BIN_EXE_cargo-riir");
    let dir = std::env::temp_dir().join(format!("riir-clean-env-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("run.jsonl"), RUN).unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        format!(
            r#"
[diff]
old = '"{exe}" status --json run.jsonl & echo %TZ% %COLUMNS%& if defined RIIR_SECRET echo leaked'
new = '"{exe}" status --json run.jsonl & echo UTC 132'
clean_env = true
runs = 1

[diff.env]
COLUMNS = "132"

[[diff.case]]
name = "environment"
"#
        ),
    )
    .unwrap();
    let out = Command::new(exe)
        .args(["diff", "--json"])
        .current_dir(&dir)
        .env("TZ", "ART3")
        .env("RIIR_SECRET", "x")
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let report: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    assert_eq!(report["matched"], 1, "{report}");
    assert_eq!(report["only_exit_codes"], false, "{report}");
}

/// Windows has no signals: a program that crashes ends with a code from `0xC0000000` on.
#[test]
fn a_crash_is_not_an_exit_code_like_any_other() {
    let exe = env!("CARGO_BIN_EXE_cargo-riir");
    let dir = std::env::temp_dir().join(format!("riir-crash-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    // An access violation, 0xC0000005.
    let crash = "echo same& exit -1073741819";
    let diff = |old: &str| -> serde_json::Value {
        let contract = format!(
            "[diff]\nold = '{old}'\nnew = '{crash}'\nruns = 1\n[[diff.case]]\nname = 'x'\n[[diff.accept]]\ncase = 'x'\nreason = 'known'\n"
        );
        std::fs::write(dir.join("riir.toml"), contract).unwrap();
        let out = Command::new(exe)
            .args(["diff", "--json"])
            .current_dir(&dir)
            .output()
            .unwrap();
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
    };
    // Two programs that crash the same way do not match, and no entry covers a port that does.
    for (old, problem) in [
        (crash, "both programs crashed"),
        ("echo same", "the port crashes (0xC0000005)"),
    ] {
        let report = diff(old);
        assert_eq!(report["failed"], 1, "{report}");
        assert!(report.to_string().contains(problem), "{report}");
    }
    let _ = std::fs::remove_dir_all(&dir);
}

/// Generated option values reach a program through variables, so cmd's `& ^ % | < >` in a value
/// are plain text: `"%RIIR_ARG_n%"` is all the command line holds.
#[test]
fn fuzzed_option_values_pass_through_cmd_as_they_are() {
    let exe = env!("CARGO_BIN_EXE_cargo-riir");
    let dir = std::env::temp_dir().join(format!("riir-fuzz-args-cmd-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "one\n").unwrap();
    std::fs::write(
        dir.join("riir.toml"),
        "[diff]\nold = 'echo'\nnew = 'echo x'\ninputs = ['corpus']\nruns = 1\n\
         [diff.fuzz]\nargs = [['--sep', 'a&b^c%d|e<f>g']]\n",
    )
    .unwrap();
    let out = Command::new(exe)
        .args(["diff", "--json", "--fuzz", "30", "--seed", "1"])
        .current_dir(&dir)
        .output()
        .unwrap();
    let report: serde_json::Value = serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)));
    let _ = std::fs::remove_dir_all(&dir);
    let printed: Vec<&str> = report["cases"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c["first_diff"]["old"].as_str())
        .collect();
    assert!(
        printed.iter().any(|l| l.contains("\"a&b^c%d|e<f>g\"")),
        "{report}"
    );
    assert!(printed.iter().all(|l| !l.contains("RIIR_ARG")), "{report}");
}

/// cmd ends with 1 for a program that it does not find, so it is looked for: it never ran, and no
/// generated input is kept. One that is there and ends with 1 ran.
#[test]
fn a_program_that_is_not_there_never_ran() {
    let exe = env!("CARGO_BIN_EXE_cargo-riir");
    let dir = std::env::temp_dir().join(format!("riir-not-there-cmd-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a.txt"), "one\n").unwrap();
    let diff = |old: &str| -> serde_json::Value {
        let out = Command::new(exe)
            .args([
                "diff", "--json", "--fuzz", "3", "--old", old, "--new", "type {}",
            ])
            .args(["--inputs", "corpus"])
            .current_dir(&dir)
            .output()
            .unwrap();
        serde_json::from_slice(&out.stdout)
            .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
    };
    let report = diff("riir-no-such-program {}");
    assert_eq!(report["never_ran"][0]["program"], "old", "{report}");
    assert!(report["fuzz"]["findings"].is_null(), "{report}");
    assert!(!dir.join(".riir/findings").exists(), "{report}");
    let report = diff("cmd /c exit 1");
    assert!(report["never_ran"].is_null(), "{report}");
    let _ = std::fs::remove_dir_all(&dir);
}

/// Without Git Bash the hooks run in PowerShell, where one that ends with something else than 0
/// blocks every call. The check has to run there, get its input and answer.
#[test]
fn the_hooks_work_in_powershell() {
    use std::io::Write;
    use std::process::Stdio;
    let exe = std::path::Path::new(env!("CARGO_BIN_EXE_cargo-riir"));
    let dir = std::env::temp_dir().join(format!("riir-hook-ps-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("riir.toml"), "[diff]\nold = 'a'\nnew = 'b'\n").unwrap();
    std::fs::write(
        dir.join("riir.migrate.toml"),
        "[unit.x]\nstatus = \"pinned\"\npin = \"abc\"\n",
    )
    .unwrap();
    let printed = Command::new(exe)
        .args(["hooks", "--plugin"])
        .output()
        .unwrap();
    let printed: serde_json::Value = serde_json::from_slice(&printed.stdout).unwrap();
    let hook = printed["hooks"]["PreToolUse"][0]["hooks"][0]["command"]
        .as_str()
        .unwrap()
        .to_string();
    let path = std::env::var("PATH").unwrap();
    let run = |command: &str, path: &str| {
        let event = serde_json::json!({
            "cwd": dir, "tool_name": "PowerShell", "tool_input": {"command": command},
        });
        let mut child = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", &hook])
            .env("PATH", path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .unwrap();
        let _ = child
            .stdin
            .take()
            .unwrap()
            .write_all(event.to_string().as_bytes());
        let out = child.wait_with_output().unwrap();
        (
            out.status.code(),
            String::from_utf8_lossy(&out.stdout).into_owned(),
        )
    };
    let with = format!("{};{path}", exe.parent().unwrap().display());
    let full = dir.join("riir.toml").display().to_string();
    for command in [
        "Set-Content -Path .\\riir.toml -Value x".to_string(),
        format!("Remove-Item '{full}'"),
        "git stash".to_string(),
    ] {
        let (code, out) = run(&command, &with);
        assert_eq!(code, Some(0), "{command}");
        assert!(out.contains("deny"), "{command}: {out}");
    }
    let (code, out) = run("Get-Content .\\riir.toml", &with);
    assert_eq!((code, out.contains("deny")), (Some(0), false), "{out}");
    // Not installed. `cargo test` puts its own directory in PATH, so only the system's is left.
    let system = format!("{}\\System32", std::env::var("SystemRoot").unwrap());
    let system = format!("{system};{system}\\WindowsPowerShell\\v1.0");
    let (code, out) = run("git stash", &system);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!((code, out.contains("deny")), (Some(0), false), "{out}");
}
