//! What a run leaves behind when it is interrupted: programs that still run, and inputs they edited.
//!
//! `std` can't catch Ctrl-C, and the programs run in groups of their own so a timeout can end them
//! with their children. So while a run lasts, a small shell stays behind, with a pipe from us as its
//! stdin. When we die for any reason, the pipe closes and the shell ends the groups that are listed
//! in a directory, puts the inputs back from the copies there, and removes the directory. A run
//! that ends in the usual way removes its entries, so the shell has nothing to do.
//!
//! Only on Unix. On Windows the console sends Ctrl-C to the programs too, and an input that was
//! being edited at that moment stays edited.

use std::sync::Mutex;

/// Wait for the pipe to close, then undo what is listed in `$1`.
#[cfg(unix)]
const SCRIPT: &str = r#"
cat >/dev/null
for f in "$1"/*.group; do
  [ -f "$f" ] && kill -KILL "-$(cat "$f")" 2>/dev/null
done
for f in "$1"/*.path; do
  [ -f "$f" ] || continue
  copy="${f%.path}.data"
  target="$(cat "$f")"
  cmp -s "$copy" "$target" 2>/dev/null || cp -f "$copy" "$target" 2>/dev/null
done
rm -rf "$1"
"#;

static SHARED: Mutex<Option<Guard>> = Mutex::new(None);

struct Guard {
    /// Runs that are using it.
    users: usize,
    #[cfg(unix)]
    shell: Option<Shell>,
}

#[cfg(unix)]
struct Shell {
    child: std::process::Child,
    pipe: std::process::ChildStdin,
    dir: std::path::PathBuf,
    next: u64,
}

fn shared() -> std::sync::MutexGuard<'static, Option<Guard>> {
    SHARED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Holds the shell open while a run lasts.
pub(super) struct Session(());

impl Session {
    pub(super) fn start() -> Session {
        let mut shared = shared();
        let guard = shared.get_or_insert_with(|| Guard {
            users: 0,
            #[cfg(unix)]
            shell: None,
        });
        guard.users += 1;
        #[cfg(unix)]
        if guard.shell.is_none() {
            guard.shell = Shell::start();
        }
        Session(())
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        let mut shared = shared();
        let Some(guard) = shared.as_mut() else { return };
        guard.users -= 1;
        if guard.users == 0 {
            #[cfg(unix)]
            if let Some(shell) = guard.shell.take() {
                shell.finish();
            }
            *shared = None;
        }
    }
}

#[cfg(unix)]
impl Shell {
    fn start() -> Option<Shell> {
        use std::process::{Command, Stdio};
        let dir = super::files::fresh_temp_dir().ok()?;
        let path = dir.0.clone();
        // Ours from now on: the shell removes it.
        std::mem::forget(dir);
        let mut command = Command::new("sh");
        command
            .args(["-c", SCRIPT, "sh"])
            .arg(&path)
            .stdin(Stdio::piped())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        // Not in our group: the Ctrl-C that ends us must not end it.
        std::os::unix::process::CommandExt::process_group(&mut command, 0);
        let mut child = command.spawn().ok()?;
        let pipe = child.stdin.take()?;
        Some(Shell {
            child,
            pipe,
            dir: path,
            next: 0,
        })
    }

    /// A run that ended in the usual way: close the pipe, and wait until the directory is gone.
    fn finish(self) {
        let Shell {
            mut child, pipe, ..
        } = self;
        drop(pipe);
        // It has little to do. Not worth a hang if something else holds the pipe open.
        for _ in 0..400 {
            if !matches!(child.try_wait(), Ok(None)) {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }
}

/// An entry of the shell's list, taken out when this goes away.
pub(super) struct Entry {
    #[cfg(unix)]
    files: Vec<std::path::PathBuf>,
}

impl Drop for Entry {
    fn drop(&mut self) {
        #[cfg(unix)]
        for file in &self.files {
            let _ = std::fs::remove_file(file);
        }
    }
}

/// Put an entry in the list, as files in its directory. `None`: there is no shell to read it.
#[cfg(unix)]
fn list(parts: &[(&str, &[u8])]) -> Option<Entry> {
    let mut shared = shared();
    let shell = shared.as_mut()?.shell.as_mut()?;
    shell.next += 1;
    let mut files = Vec::new();
    let write = |files: &mut Vec<std::path::PathBuf>| {
        for (extension, bytes) in parts {
            // Written whole, or not seen: the shell reads it when we are already dying.
            let name = shell.dir.join(format!("{}.{extension}", shell.next));
            let part = shell.dir.join(format!("{}.{extension}.part", shell.next));
            std::fs::write(&part, bytes).ok()?;
            std::fs::rename(&part, &name).ok()?;
            files.push(name);
        }
        Some(())
    };
    // The files of a half-made entry go too, which `Entry` does when it is dropped.
    let made = write(&mut files);
    let entry = Entry { files };
    made.map(|()| entry)
}

/// A program was started in the group `pid`: end it if we are gone before it ends.
#[cfg(unix)]
pub(super) fn group(pid: u32) -> Option<Entry> {
    list(&[("group", pid.to_string().as_bytes())])
}

/// A program may edit `path`, which is `data` now: put it back if we are gone before we do.
#[cfg(unix)]
pub(super) fn input(path: &std::path::Path, data: &[u8]) -> Option<Entry> {
    use std::os::unix::ffi::OsStrExt;
    let full = std::path::absolute(path).ok()?;
    let name = full.as_os_str().as_bytes();
    // A new line would be read as the end of the name.
    if name.contains(&b'\n') {
        return None;
    }
    list(&[("data", data), ("path", name)])
}

#[cfg(not(unix))]
pub(super) fn group(_: u32) -> Option<Entry> {
    None
}

#[cfg(not(unix))]
pub(super) fn input(_: &std::path::Path, _: &[u8]) -> Option<Entry> {
    None
}
