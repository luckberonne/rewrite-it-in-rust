//! Ending what a command started, and seeing what it left behind.

use std::process::{Child, Command, Stdio};

/// A shell that signals the group a command started. It has to be the shell's own `kill`: the
/// program of that name comes with procps, which slim Debian images don't have. No `--` before the
/// group, which the builtin of BusyBox does not take.
fn signal_group(signal: &str, group: u32) -> Command {
    let mut command = Command::new("sh");
    let script = format!("kill {signal} \"-$1\"");
    command.args(["-c", &script, "sh", &group.to_string()]);
    command
}

/// Ask a group to end. Windows has no way to ask that a program without a window listens to.
pub(crate) fn terminate(group: u32) {
    if cfg!(unix) {
        let _ = signal_group("-TERM", group)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

pub(crate) fn kill_tree(child: &mut Child) {
    let pid = child.id();
    let mut killer = if cfg!(windows) {
        let mut c = Command::new("taskkill");
        c.args(["/F", "/T", "/PID", &pid.to_string()]);
        c
    } else {
        signal_group("-KILL", pid)
    };
    let _ = killer
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    let _ = child.kill();
}

/// Whether a command left processes behind. They are in the group it started.
#[cfg(unix)]
pub(crate) fn group_is_alive(pid: u32) -> bool {
    let signalled = signal_group("-0", pid)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    signalled.is_ok_and(|s| s.success()) && !only_zombies(pid)
}

/// Windows has no process groups. A process that still writes keeps its files open, and moving
/// them fails.
#[cfg(not(unix))]
pub(crate) fn group_is_alive(_: u32) -> bool {
    false
}

/// In a container whose first process doesn't collect orphans, a finished one still gets signals.
#[cfg(unix)]
fn only_zombies(group: u32) -> bool {
    let Ok(processes) = std::fs::read_dir("/proc") else {
        return false;
    };
    let mut states = processes.flatten().filter_map(|p| {
        // `pid (name) state parent group …`, and the name can hold anything, `)` included.
        let stat = std::fs::read_to_string(p.path().join("stat")).ok()?;
        let mut fields = stat[stat.rfind(')')? + 1..].split_whitespace();
        let state = fields.next()?.to_string();
        (fields.nth(1)?.parse() == Ok(group)).then_some(state)
    });
    // Without a readable list of processes, trust the signal.
    states.next().is_some_and(|first| first == "Z") && states.all(|s| s == "Z")
}
