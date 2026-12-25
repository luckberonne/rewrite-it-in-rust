//! What a run left on disk: listing it without following links, moving it away, removing it.

use super::input::After;
use super::spelling::Spelling;
use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs::Metadata;
use std::io;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

/// A directory of ours that goes away with its owner.
pub(crate) struct Scratch(pub(crate) PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        // What can't be deleted stays in the temporary directory: that says nothing about the port.
        let _ = remove(&self.0);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Kind {
    File,
    Dir,
    /// Never followed: it can point anywhere.
    Link(PathBuf),
    /// Never opened: reading a pipe waits for a writer.
    Special(&'static str),
}

impl Kind {
    pub(super) fn name(&self) -> &'static str {
        match self {
            Kind::File => "a file",
            Kind::Dir => "a directory",
            Kind::Link(_) => "a symbolic link",
            Kind::Special(name) => name,
        }
    }
}

/// How the contract names something a program wrote.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Name {
    /// Relative to the directory that holds `{out}`: a command can also write to `{out}.log`.
    Out(PathBuf),
    /// Relative to where the commands run.
    Listed(PathBuf),
    /// The input of the case, edited in place.
    Input(PathBuf),
}

/// The name of the directory that `{out}` stands for.
pub(super) const OUT_DIR: &str = "out";

impl Name {
    fn child(&self, name: OsString) -> Self {
        match self {
            Name::Out(path) => Name::Out(path.join(name)),
            Name::Listed(path) => Name::Listed(path.join(name)),
            Name::Input(path) => Name::Input(path.join(name)),
        }
    }

    pub(super) fn is_in(&self, dir: &Name) -> bool {
        match (self, dir) {
            (Name::Out(path), Name::Out(dir)) | (Name::Listed(path), Name::Listed(dir)) => {
                path.starts_with(dir)
            }
            _ => false,
        }
    }

    /// The path that `ignore` patterns see: from `{out}`, or from where the commands run. Nothing
    /// for the directories that were there before the program.
    pub(super) fn inner(&self) -> Option<&Path> {
        let path = match self {
            Name::Out(path) => path.strip_prefix(OUT_DIR).unwrap_or(path),
            Name::Listed(path) | Name::Input(path) => path,
        };
        (!path.as_os_str().is_empty()).then_some(path)
    }

    pub(super) fn show(&self) -> String {
        match self {
            Name::Input(_) => "{}".to_string(),
            Name::Listed(path) => show_path(path),
            Name::Out(path) => {
                let shown = show_path(path);
                match shown.strip_prefix(OUT_DIR) {
                    Some(rest) => format!("{{out}}{rest}"),
                    None => format!("{{out}}/../{shown}"),
                }
            }
        }
    }
}

/// A path for reports: with `/` everywhere, and without the control characters or the invalid text
/// a program can put in a file name.
pub(super) fn show_path(path: &Path) -> String {
    let mut shown = String::new();
    for part in path {
        if part == "/" || part == "\\" {
            shown.push('/');
            continue;
        }
        if !shown.is_empty() && !shown.ends_with('/') {
            shown.push('/');
        }
        match part.to_str() {
            Some(s) if !s.contains(char::is_control) => shown.push_str(s),
            Some(s) => shown.extend(s.escape_debug()),
            None => shown.push_str(&part.as_encoded_bytes().escape_ascii().to_string()),
        }
    }
    shown
}

pub(super) struct Entry {
    pub(super) kind: Kind,
    /// Where it is now, to read its contents.
    pub(super) at: PathBuf,
    /// Unix permissions; elsewhere, whether it is read-only.
    pub(super) mode: u32,
}

/// Everything one run left in the places under comparison.
#[derive(Default)]
pub(super) struct Tree {
    pub(super) entries: BTreeMap<Name, Entry>,
    /// What could not be listed. A place nobody could read was not compared.
    pub(super) errors: Vec<(Name, String)>,
    /// The input, which is an output when the program edited it.
    pub(super) input: Option<After>,
    /// How this run's own paths can be written in its outputs.
    pub(super) spelling: Spelling,
    /// Deleted with the tree.
    pub(super) kept: Vec<Scratch>,
}

impl Tree {
    /// The file that the reports call `path` is there and this tool can't read it.
    pub(super) fn unreadable(&self, path: &str) -> bool {
        let is = |name: &Name| name.show() == path;
        self.errors.iter().any(|(name, _)| is(name))
            || self
                .entries
                .iter()
                .any(|(name, e)| is(name) && std::fs::File::open(&e.at).is_err())
    }
}

impl Tree {
    /// What there is under a name, the input included.
    pub(super) fn get(&self, name: &Name) -> Option<&Entry> {
        match &self.input {
            Some(after) if after.name == *name => after.entry.as_ref(),
            _ => self.entries.get(name),
        }
    }

    pub(super) fn edits_input(&self) -> bool {
        self.input.as_ref().is_some_and(|after| after.edited)
    }

    /// List `at` and everything below it, under `name`. Nothing there: nothing to add.
    pub(super) fn add(&mut self, name: Name, at: PathBuf) {
        // Not recursive: a program can nest directories deeper than the stack goes.
        let mut todo = vec![(name, at)];
        while let Some((name, at)) = todo.pop() {
            let listed = entry(&at).and_then(|found| {
                if let Some(Entry {
                    kind: Kind::Dir, ..
                }) = found
                {
                    for child in std::fs::read_dir(&at)? {
                        let child = child?;
                        todo.push((name.child(child.file_name()), child.path()));
                    }
                }
                Ok(found)
            });
            match listed {
                Ok(Some(entry)) => {
                    self.entries.insert(name, entry);
                }
                Ok(None) => {}
                Err(e) => self.errors.push((name, e.to_string())),
            }
        }
    }
}

/// What is at `at`, if anything is.
pub(super) fn entry(at: &Path) -> io::Result<Option<Entry>> {
    let meta = match std::fs::symlink_metadata(at) {
        Ok(meta) => meta,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e),
    };
    let kind = if meta.is_dir() {
        Kind::Dir
    } else if meta.is_file() {
        Kind::File
    } else if meta.is_symlink() {
        Kind::Link(std::fs::read_link(at)?)
    } else {
        Kind::Special(special(&meta))
    };
    Ok(Some(Entry {
        kind,
        at: at.to_path_buf(),
        mode: mode(&meta),
    }))
}

#[cfg(unix)]
fn special(meta: &Metadata) -> &'static str {
    use std::os::unix::fs::FileTypeExt;
    let kind = meta.file_type();
    if kind.is_fifo() {
        "a pipe"
    } else if kind.is_socket() {
        "a socket"
    } else {
        "a device"
    }
}

#[cfg(not(unix))]
fn special(_: &Metadata) -> &'static str {
    "a special file"
}

#[cfg(unix)]
fn mode(meta: &Metadata) -> u32 {
    std::os::unix::fs::PermissionsExt::mode(&meta.permissions()) & 0o7777
}

#[cfg(not(unix))]
fn mode(meta: &Metadata) -> u32 {
    if meta.permissions().readonly() {
        0o444
    } else {
        0o666
    }
}

/// Move what a run left at `from`. `false`: there is nothing at `from`.
pub(super) fn take(from: &Path, to: &Path) -> io::Result<bool> {
    let meta = match std::fs::symlink_metadata(from) {
        Ok(meta) => meta,
        Err(e) if is_missing(&e) => return Ok(false),
        Err(e) => return Err(e),
    };
    // Unix does not move a directory it can't write to, because its `..` changes.
    let locked = cfg!(unix) && meta.is_dir() && mode(&meta) & 0o200 == 0;
    if locked {
        std::fs::set_permissions(from, writable(&meta))?;
    }
    // Windows refuses while the program, or an antivirus reading its files, still holds one open.
    let mut tries = if cfg!(windows) { 50 } else { 0 };
    while let Err(e) = std::fs::rename(from, to) {
        if tries == 0 {
            return Err(e);
        }
        tries -= 1;
        thread::sleep(Duration::from_millis(20));
    }
    if locked {
        std::fs::set_permissions(to, meta.permissions())?;
    }
    Ok(true)
}

fn is_missing(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::NotFound
}

/// Delete a file or a tree, also when the program left read-only files or directories in it.
pub(super) fn remove(path: &Path) -> io::Result<()> {
    let is_dir = match std::fs::symlink_metadata(path) {
        Ok(meta) => meta.is_dir(),
        Err(e) if is_missing(&e) => return Ok(()),
        Err(e) => return Err(e),
    };
    let delete = || {
        if is_dir {
            std::fs::remove_dir_all(path)
        } else {
            std::fs::remove_file(path)
        }
    };
    delete().or_else(|_| {
        unlock(path);
        delete()
    })
}

/// Make everything under `path` deletable: on Unix that depends on the directory, on Windows on
/// the file.
fn unlock(path: &Path) {
    let mut todo = vec![path.to_path_buf()];
    while let Some(path) = todo.pop() {
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.is_symlink() || (cfg!(unix) && !meta.is_dir()) {
            continue;
        }
        let _ = std::fs::set_permissions(&path, writable(&meta));
        if meta.is_dir() {
            todo.extend(
                std::fs::read_dir(&path)
                    .into_iter()
                    .flatten()
                    .flatten()
                    .map(|e| e.path()),
            );
        }
    }
}

#[cfg(unix)]
pub(super) fn writable(meta: &Metadata) -> std::fs::Permissions {
    std::os::unix::fs::PermissionsExt::from_mode(mode(meta) | 0o700)
}

/// Off Unix, read-only is one flag, and clearing it opens the file to nobody else.
#[cfg(not(unix))]
#[expect(clippy::permissions_set_readonly_false)]
pub(super) fn writable(meta: &Metadata) -> std::fs::Permissions {
    let mut permissions = meta.permissions();
    permissions.set_readonly(false);
    permissions
}
