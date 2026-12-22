//! End-to-end: what a command starts is ended with it, on a system without the `kill` program.
#![cfg(unix)]

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::thread::sleep;
use std::time::Duration;

/// A project, and a `PATH` with what the commands below use and no `kill`, as on a slim Debian.
fn project(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("riir-processes-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("bin")).unwrap();
    std::fs::create_dir_all(dir.join("corpus")).unwrap();
    std::fs::write(dir.join("corpus/a"), "a\n").unwrap();
    let path = std::env::var_os("PATH").unwrap();
    for program in ["sh", "cat", "sleep"] {
        let real = std::env::split_paths(&path)
            .map(|d| d.join(program))
            .find(|p| p.is_file())
            .unwrap();
        std::os::unix::fs::symlink(real, dir.join("bin").join(program)).unwrap();
    }
    dir
}

fn diff(dir: &Path, old: &str, new: &str, more: &[&str]) -> Value {
    let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
        .args(["diff", "--old", old, "--new", new, "--inputs", "corpus"])
        .args(["--runs", "1", "--timeout", "0.5", "--json"])
        .args(more)
        .current_dir(dir)
        .env("PATH", dir.join("bin"))
        .output()
        .unwrap();
    serde_json::from_slice(&out.stdout)
        .unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&out.stderr)))
}

/// Whether something a command started lived long enough to leave its mark.
fn survived(dir: &Path) -> bool {
    sleep(Duration::from_millis(2500));
    dir.join("survived").exists()
}

#[test]
fn a_timeout_ends_what_the_program_started() {
    let dir = project("timeout");
    let mark = dir.join("survived");
    let old = format!("(sleep 2; : > '{}') | cat; cat {{}}", mark.display());
    let r = diff(&dir, &old, "cat {}", &[]);
    assert!(r["cases"][0].to_string().contains("timed out"), "{r}");
    assert!(!survived(&dir), "the program's children are still running");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn a_process_left_writing_is_seen_and_ended() {
    let dir = project("linger");
    let mark = dir.join("survived");
    // It holds no pipe, so only its group says that it is there.
    let old = format!(
        "cat {{}} > {{out}}/a; (sleep 2; : > '{}') >/dev/null 2>&1 &",
        mark.display()
    );
    let r = diff(&dir, &old, "cat {} > {out}/a", &[]);
    assert!(
        r["cases"][0].to_string().contains("left a process running"),
        "{r}"
    );
    assert!(!survived(&dir), "the process is still running");
    let _ = std::fs::remove_dir_all(&dir);
}
