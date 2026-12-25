//! A lock for the state file, so that two runs at once cannot lose each other's change.
//!
//! The lock is a file created with `create_new`, which the file system grants to one process only.
//! A run that died holding it leaves the file behind: it is taken over once it is older than
//! [`STALE`], far longer than the few milliseconds a change takes. The state is written through a
//! temporary file and renamed, so a reader never sees half of it, lock or no lock.
//!
//! Windows answers "access denied", not "already exists", for a lock file that another process is
//! still deleting. That is waited for like a held lock; if it lasts, it is what the error says.

use anyhow::{Context, Result, bail};
use std::fs::OpenOptions;
use std::io::{ErrorKind, Write as _};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const STALE: Duration = Duration::from_secs(30);
const WAIT: Duration = Duration::from_secs(15);
const POLL: Duration = Duration::from_millis(25);

/// Held until dropped.
pub struct Lock {
    path: PathBuf,
}

impl Lock {
    pub fn take(state_file: &Path) -> Result<Self> {
        Self::take_within(state_file, WAIT)
    }

    fn take_within(state_file: &Path, wait: Duration) -> Result<Self> {
        let mut name = state_file.file_name().unwrap_or_default().to_os_string();
        name.push(".lock");
        let path = state_file.with_file_name(name);
        let start = Instant::now();
        loop {
            let refused = match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    let _ = writeln!(file, "{}", std::process::id());
                    return Ok(Lock { path });
                }
                Err(e) => e,
            };
            let held = refused.kind() == ErrorKind::AlreadyExists;
            let deleting = cfg!(windows) && refused.kind() == ErrorKind::PermissionDenied;
            if !held && !deleting {
                return Err(refused).with_context(|| format!("cannot lock {}", path.display()));
            }
            if held && is_stale(&path) {
                match std::fs::remove_file(&path) {
                    Ok(()) => continue,
                    // Gone already, or worth another try: another run may be taking it over.
                    Err(e) if start.elapsed() <= wait || e.kind() == ErrorKind::NotFound => {}
                    Err(e) => {
                        return Err(e).with_context(|| {
                            format!("cannot remove the old lock {}", path.display())
                        });
                    }
                }
            }
            if start.elapsed() > wait {
                if deleting {
                    return Err(refused).with_context(|| format!("cannot lock {}", path.display()));
                }
                bail!(
                    "{} has been locked for {} seconds by another run: if none is running, delete it",
                    path.display(),
                    wait.as_secs()
                );
            }
            std::thread::sleep(POLL);
        }
    }
}

fn is_stale(path: &Path) -> bool {
    std::fs::metadata(path)
        .and_then(|m| m.modified())
        .is_ok_and(|t| t.elapsed().is_ok_and(|age| age > STALE))
}

impl Drop for Lock {
    fn drop(&mut self) {
        let _ = std::fs::remove_file(&self.path);
    }
}

/// Write through a temporary file in the same folder, then rename it over the target.
pub fn write_atomic(path: &Path, text: &str) -> Result<()> {
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let temporary = path.with_file_name(name);
    let done = std::fs::write(&temporary, text).and_then(|()| std::fs::rename(&temporary, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }
    done.with_context(|| format!("cannot write {}", path.display()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("riir-lock-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir(&dir).unwrap();
        dir
    }

    /// Windows refuses access to a lock file that is still being deleted: that is a busy lock.
    #[test]
    fn many_takers_at_once_all_get_the_lock() {
        let dir = folder("many");
        let state = dir.join("state.toml");
        let failed: Vec<String> = std::thread::scope(|scope| {
            let takers: Vec<_> = (0..32)
                .map(|_| {
                    scope.spawn(|| {
                        (0..200)
                            .filter_map(|_| Lock::take(&state).err().map(|e| format!("{e:#}")))
                            .collect::<Vec<_>>()
                    })
                })
                .collect();
            takers.into_iter().flat_map(|t| t.join().unwrap()).collect()
        });
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(
            failed.is_empty(),
            "{} failed: {:?}",
            failed.len(),
            failed.first()
        );
    }

    fn refusal(state: &Path) -> String {
        match Lock::take_within(state, Duration::from_millis(100)) {
            Ok(_) => String::new(),
            Err(e) => format!("{e:#}"),
        }
    }

    #[cfg(windows)]
    #[test]
    fn a_folder_that_refuses_new_files_is_not_called_a_held_lock() {
        let dir = folder("denied");
        // Everyone (S-1-1-0) may not add a file to the folder.
        let icacls = |args: [&str; 2]| {
            let ran = std::process::Command::new("icacls")
                .arg(&dir)
                .args(args)
                .output()
                .unwrap();
            assert!(ran.status.success(), "{ran:?}");
        };
        icacls(["/deny", "*S-1-1-0:(WD)"]);
        let said = refusal(&dir.join("state.toml"));
        icacls(["/remove:d", "*S-1-1-0"]);
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(
            said.contains("cannot lock") && said.contains("os error 5"),
            "{said}"
        );
    }

    /// Neither for a new lock nor, with an old one left behind, an endless try to remove it.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_refuses_writes_ends_in_an_error() {
        use std::os::unix::fs::PermissionsExt;
        let dir = folder("denied");
        let state = dir.join("state.toml");
        let mode = |mode| {
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        mode(0o500);
        // Root writes anywhere: nothing to see then.
        let root = std::fs::write(dir.join("probe"), "").is_ok();
        let new = refusal(&state);
        mode(0o700);
        let old = std::fs::File::create(dir.join("state.toml.lock")).unwrap();
        old.set_modified(std::time::SystemTime::now() - STALE * 2)
            .unwrap();
        mode(0o500);
        let left = refusal(&state);
        mode(0o700);
        std::fs::remove_dir_all(&dir).unwrap();
        if !root {
            assert!(
                new.contains("cannot lock") && new.contains("os error 13"),
                "{new}"
            );
            assert!(left.contains("cannot remove the old lock"), "{left}");
        }
    }
}
