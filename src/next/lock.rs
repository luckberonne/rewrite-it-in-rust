//! A lock for the state file, so that two runs at once cannot lose each other's change.
//!
//! The lock is a file created with `create_new`, which the file system grants to one process only.
//! A run that died holding it leaves the file behind: it is taken over once it is older than
//! [`STALE`], far longer than the few milliseconds a change takes. The state is written through a
//! temporary file and renamed, so a reader never sees half of it, lock or no lock.

use anyhow::{Context, Result, bail};
use std::fs::OpenOptions;
use std::io::Write as _;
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
        let mut name = state_file.file_name().unwrap_or_default().to_os_string();
        name.push(".lock");
        let path = state_file.with_file_name(name);
        let start = Instant::now();
        loop {
            match OpenOptions::new().write(true).create_new(true).open(&path) {
                Ok(mut file) => {
                    let _ = writeln!(file, "{}", std::process::id());
                    return Ok(Lock { path });
                }
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                    if is_stale(&path) {
                        let _ = std::fs::remove_file(&path);
                        continue;
                    }
                    if start.elapsed() > WAIT {
                        bail!(
                            "{} has been locked for {} seconds by another run: if none is running, delete it",
                            path.display(),
                            WAIT.as_secs()
                        );
                    }
                    std::thread::sleep(POLL);
                }
                Err(e) => {
                    return Err(e).with_context(|| format!("cannot lock {}", path.display()));
                }
            }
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
}
