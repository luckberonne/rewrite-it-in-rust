//! Every run starts from the input as it was, and the corpus stays as it was.
//!
//! A formatter or `sed -i` edits its input in place: the second program would read what the first
//! one left, and find nothing to do. Handing out a copy elsewhere is no way out, because programs
//! read the files next to their input, and two that can't find them agree on the same error. So the
//! path stays, the original is put back after each run, and the edited file is compared like any
//! other output.

use super::files::fresh_temp_dir;
use super::tree::{Entry, Kind, Name, Tree, entry, remove, writable};
use std::fs::{File, Permissions};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::time::SystemTime;

/// Larger inputs are only checked: a change in one fails the case.
const KEPT: u64 = 64 * 1024 * 1024;

/// An input before any program saw it.
pub(super) struct Original {
    /// As the contract names it.
    name: PathBuf,
    path: PathBuf,
    /// Where it points, when the input is a symbolic link.
    link: Option<PathBuf>,
    /// `None` over [`KEPT`] bytes.
    data: Option<Vec<u8>>,
    size: u64,
    modified: Option<SystemTime>,
    permissions: Permissions,
    /// A copy of it, once it could not be put back.
    kept: OnceLock<Option<PathBuf>>,
}

/// The input after a run.
pub(super) struct After {
    pub(super) name: Name,
    /// `None`: the program deleted it.
    pub(super) entry: Option<Entry>,
    pub(super) edited: bool,
}

impl Original {
    pub(super) fn read(name: &Path, path: PathBuf) -> io::Result<Self> {
        let meta = std::fs::metadata(&path)?;
        let data = if meta.len() <= KEPT {
            Some(std::fs::read(&path)?)
        } else {
            None
        };
        Ok(Original {
            name: name.to_path_buf(),
            link: std::fs::read_link(&path).ok(),
            data,
            size: meta.len(),
            modified: meta.modified().ok(),
            permissions: meta.permissions(),
            kept: OnceLock::new(),
            path,
        })
    }

    /// Its contents are held, so whatever a program does to them can be undone.
    pub(super) fn can_be_put_back(&self) -> bool {
        self.data.is_some()
    }

    /// Put it back if a program left it changed. Only while none is running.
    pub(super) fn restore(&self) {
        if !self.is_intact() {
            // The case that runs next says what is wrong with a file that can't be written.
            let _ = self.put_back();
        }
    }

    /// Have the input put back if we are interrupted while a program may be editing it.
    pub(super) fn protect(&self) -> Option<super::reaper::Entry> {
        super::reaper::input(&self.path, self.data.as_deref()?)
    }

    /// See what a run did to the input, note it in `tree`, and undo it.
    pub(super) fn check(&self, tree: &mut Tree) {
        let edited = !self.is_intact();
        let name = Name::Input(self.name.clone());
        let found = if edited {
            self.keep_edited(tree)
        } else {
            self.now()
        };
        let entry = found.unwrap_or_else(|e| {
            tree.errors.push((name.clone(), e.to_string()));
            None
        });
        if edited && let Err(e) = self.put_back() {
            let text = format!(
                "the program edited it, and it can't be put back ({e}): let the commands work on \
                 a copy, `cp {{}} {{out}}/copy && tool {{out}}/copy`"
            );
            tree.errors.push((name.clone(), text));
        }
        tree.input = Some(After {
            name,
            entry,
            edited,
        });
    }

    fn is_intact(&self) -> bool {
        let Ok(meta) = std::fs::metadata(&self.path) else {
            return false;
        };
        let modified = meta.modified().ok();
        if !meta.is_file()
            || std::fs::read_link(&self.path).ok() != self.link
            || meta.permissions() != self.permissions
        {
            return false;
        }
        match &self.data {
            None => meta.len() == self.size && modified == self.modified,
            Some(data) => {
                let same = std::fs::read(&self.path).is_ok_and(|now| now == *data);
                if same && modified != self.modified {
                    // Written again with the same contents. The next run may look at the date.
                    self.restore_date();
                }
                same
            }
        }
    }

    /// What is there now. An input that was a link and still is one stands for the file behind it.
    fn now(&self) -> io::Result<Option<Entry>> {
        match entry(&self.path)? {
            Some(Entry {
                kind: Kind::Link(to),
                ..
            }) if Some(&to) == self.link.as_ref() => entry(&std::fs::canonicalize(&self.path)?),
            found => Ok(found),
        }
    }

    /// Copy what the program made of the input to a place of its own.
    fn keep_edited(&self, tree: &mut Tree) -> io::Result<Option<Entry>> {
        let Some(mut found) = self.now()? else {
            return Ok(None);
        };
        if found.kind == Kind::File && self.data.is_some() {
            let home = fresh_temp_dir().map_err(|e| io::Error::other(format!("{e:#}")))?;
            let copy = home.0.join("input");
            tree.kept.push(home);
            std::fs::copy(&found.at, &copy)?;
            found.at = copy;
        }
        Ok(Some(found))
    }

    fn put_back(&self) -> io::Result<()> {
        let Some(data) = &self.data else {
            return Err(io::Error::other(format!("it is over {} MiB", KEPT >> 20)));
        };
        if std::fs::read_link(&self.path).ok() != self.link {
            remove(&self.path)?;
            if let Some(to) = &self.link {
                symlink(to, &self.path)?;
            }
        }
        match std::fs::metadata(&self.path) {
            // Only its owner can do this. Others may still be able to write.
            Ok(meta) if meta.is_file() => {
                let _ = std::fs::set_permissions(&self.path, writable(&meta));
            }
            Ok(_) => remove(&self.path)?,
            Err(_) => {}
        }
        std::fs::write(&self.path, data).map_err(|e| self.keep_original(data, e))?;
        if std::fs::metadata(&self.path)?.permissions() != self.permissions {
            std::fs::set_permissions(&self.path, self.permissions.clone())?;
        }
        self.restore_date();
        Ok(())
    }

    /// The input can't be written, so this is the last chance to keep what it was.
    fn keep_original(&self, data: &[u8], e: io::Error) -> io::Error {
        let kept = self.kept.get_or_init(|| {
            let home = fresh_temp_dir().ok()?;
            let copy = home.0.join(self.path.file_name()?);
            std::fs::write(&copy, data).ok()?;
            // Not deleted when this run ends.
            std::mem::forget(home);
            Some(copy)
        });
        match kept {
            Some(copy) => io::Error::other(format!("{e}; the original is in {}", copy.display())),
            None => e,
        }
    }

    /// As well as possible: a program that prints the date sees the same one twice, and build
    /// tools find nothing new.
    fn restore_date(&self) {
        // Unix lets the owner change the date of a file open for reading; Windows doesn't.
        let file = if cfg!(windows) {
            File::options().write(true).open(&self.path)
        } else {
            File::open(&self.path)
        };
        if let (Ok(file), Some(modified)) = (file, self.modified) {
            let _ = file.set_modified(modified);
        }
    }
}

#[cfg(unix)]
fn symlink(to: &Path, at: &Path) -> io::Result<()> {
    std::os::unix::fs::symlink(to, at)
}

#[cfg(windows)]
fn symlink(to: &Path, at: &Path) -> io::Result<()> {
    std::os::windows::fs::symlink_file(to, at)
}

#[cfg(not(any(unix, windows)))]
fn symlink(_: &Path, _: &Path) -> io::Result<()> {
    Err(io::ErrorKind::Unsupported.into())
}
