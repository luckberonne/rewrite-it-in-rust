//! The files a program wrote, to and from a recording.

use super::format::FileEntry;
use crate::diff::exec::{MAX_OUTPUT, RunOutput};
use crate::diff::files::{FileRules, OUT, fresh_temp_dir};
use crate::diff::spelling::Spelling;
use crate::diff::tree::{Entry, Kind, Name, OUT_DIR, Tree, entry as entry_at};
use crate::diff::written::is_text;
use anyhow::{Context, Result, bail};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// The permissions that new files get here. They depend on the umask of each machine, so a
/// recording says "the ones of a new file" and not `644`, or every file would differ on a machine
/// that gives `664`.
#[derive(Debug, Clone, Copy)]
pub(super) struct Modes {
    file: u32,
    /// Also the ones of an executable, since they start from the same.
    dir: u32,
}

/// A new file that can be executed.
const EXECUTABLE: &str = "+x";

impl Modes {
    pub(super) fn of_this_machine() -> Result<Self> {
        let probe = || -> Result<Modes> {
            let scratch = fresh_temp_dir()?;
            let (file, dir) = (scratch.0.join("file"), scratch.0.join("dir"));
            std::fs::write(&file, "")?;
            std::fs::create_dir(&dir)?;
            let mode = |path: &Path| -> Result<u32> {
                let found =
                    entry_at(path)?.with_context(|| format!("{} is gone", path.display()))?;
                Ok(found.mode)
            };
            Ok(Modes {
                file: mode(&file)?,
                dir: mode(&dir)?,
            })
        };
        probe().context("cannot tell which permissions new files get")
    }

    fn write(self, kind: &Kind, mode: u32) -> Option<String> {
        match kind {
            // The permissions of a link mean nothing.
            Kind::Link(_) => None,
            Kind::Dir if mode == self.dir => None,
            Kind::File | Kind::Special(_) if mode == self.file => None,
            Kind::File if mode == self.dir => Some(EXECUTABLE.to_string()),
            _ => Some(format!("{mode:o}")),
        }
    }

    fn read(self, kind: &Kind, mode: Option<&str>) -> Option<u32> {
        match mode {
            None if *kind == Kind::Dir => Some(self.dir),
            None => Some(self.file),
            Some(EXECUTABLE) => Some(self.dir),
            Some(octal) => u32::from_str_radix(octal, 8).ok(),
        }
    }
}

const DELETED: &str = "deleted";

/// A file that was there and is not in the recording. The contract ignored it then.
const LEFT_OUT: &str = "left out";

/// Everything a run left, ready to write. `input` is the one of the case, which is back as it was.
/// The error is a problem of that case.
pub(super) fn record(
    ran: &RunOutput,
    modes: Modes,
    rules: &FileRules,
    input: Option<&Path>,
) -> Result<Vec<(FileEntry, Vec<u8>)>> {
    let tree = &ran.files;
    let mut files = Vec::new();
    for (name, entry) in &tree.entries {
        let content = match content(tree, entry) {
            Ok(content) => content,
            // Nobody compares it now, but the contract may ask for it later.
            Err(_) if rules.ignored(name, false).is_some() => {
                files.push(left_out(name)?);
                continue;
            }
            Err(e) => bail!("`{}` {e:#}", name.show()),
        };
        let mode = modes.write(&entry.kind, entry.mode);
        files.push((describe(path(name)?, entry, mode)?, content));
    }
    // The ones that count were refused already.
    for (name, _) in &tree.errors {
        files.push(left_out(name)?);
    }
    if let Some(after) = tree.input.as_ref().filter(|after| after.edited) {
        let path = path(&after.name)?;
        files.push(match &after.entry {
            Some(entry) => {
                let content = content(tree, entry).context("the edited input")?;
                // The input had the ones of a file that git or a person made: only a change counts.
                let before = input.map(entry_at).transpose()?.flatten();
                let same = before.is_some_and(|before| before.mode == entry.mode);
                let mode = (!same).then(|| format!("{:o}", entry.mode));
                (describe(path, entry, mode)?, content)
            }
            None => (
                FileEntry {
                    path,
                    kind: DELETED.to_string(),
                    mode: None,
                    target: None,
                },
                Vec::new(),
            ),
        });
    }
    Ok(files)
}

fn left_out(name: &Name) -> Result<(FileEntry, Vec<u8>)> {
    let entry = FileEntry {
        path: path(name)?,
        kind: LEFT_OUT.to_string(),
        mode: None,
        target: None,
    };
    Ok((entry, Vec::new()))
}

fn describe(path: String, entry: &Entry, mode: Option<String>) -> Result<FileEntry> {
    let (kind, target) = match &entry.kind {
        Kind::File => ("file", None),
        Kind::Dir => ("dir", None),
        Kind::Link(to) => ("link", Some(text(to)?)),
        Kind::Special(name) => (*name, None),
    };
    Ok(FileEntry {
        path,
        kind: kind.to_string(),
        mode,
        target,
    })
}

/// The contents of a file. In a text, the path of `{out}` reads `{out}`.
fn content(tree: &Tree, entry: &Entry) -> Result<Vec<u8>> {
    if entry.kind != Kind::File {
        return Ok(Vec::new());
    }
    let size = std::fs::metadata(&entry.at).context("can't be read")?.len();
    if size > MAX_OUTPUT as u64 {
        bail!(
            "is over {} MiB, too large for a recording: ignore it in [diff.files], or record a \
             smaller case",
            MAX_OUTPUT >> 20
        );
    }
    let data = std::fs::read(&entry.at).context("can't be read")?;
    Ok(if is_text(&data) {
        tree.spelling
            .apply(&data, &mut BTreeSet::new())
            .into_owned()
    } else {
        data
    })
}

fn text(path: &Path) -> Result<String> {
    match path.to_str() {
        Some(text) => Ok(text.to_string()),
        None => bail!(
            "`{}`: a recording can't hold a name that is not UTF-8",
            path.display()
        ),
    }
}

/// Like [`Name::show`], but nothing is escaped or left out: it has to come back as it was.
fn path(name: &Name) -> Result<String> {
    let (start, path) = match name {
        Name::Input(_) => return Ok("{}".to_string()),
        Name::Listed(path) => ("", path.as_path()),
        Name::Out(path) => match path.strip_prefix(OUT_DIR) {
            Ok(inside) => (OUT, inside),
            Err(_) => ("{out}/..", path.as_path()),
        },
    };
    let mut parts = Vec::new();
    if !start.is_empty() {
        parts.push(start.to_string());
    }
    for part in path {
        parts.push(text(Path::new(part))?);
    }
    Ok(parts.join("/"))
}

/// The name behind a [`path`]. `input` is the one of the case.
fn name(path: &str, input: Option<&Path>) -> Option<Name> {
    let join = |start: &str, rest: &str| {
        let parts = rest.split('/').filter(|part| !part.is_empty());
        parts.fold(PathBuf::from(start), |path, part| path.join(part))
    };
    // `{out}/..a` is in `{out}`.
    let outside = path
        .strip_prefix("{out}/..")
        .filter(|rest| rest.is_empty() || rest.starts_with('/'));
    if path == "{}" {
        input.map(|input| Name::Input(input.to_path_buf()))
    } else if let Some(rest) = outside {
        Some(Name::Out(join("", rest)))
    } else if let Some(rest) = path.strip_prefix(OUT) {
        Some(Name::Out(join(OUT_DIR, rest)))
    } else {
        Some(Name::Listed(join("", path)))
    }
}

/// Put recorded files in `tree`, as if a program had just written them.
pub(super) fn play(
    files: &[(FileEntry, Vec<u8>)],
    modes: Modes,
    input: Option<&Path>,
    tree: &mut Tree,
) -> Result<()> {
    tree.spelling = Spelling::recorded();
    if files.is_empty() {
        return Ok(());
    }
    let home = fresh_temp_dir()?;
    for (i, (file, content)) in files.iter().enumerate() {
        let damaged = || {
            format!(
                "the recording has a file it can't describe: `{}`",
                file.path
            )
        };
        let name = name(&file.path, input).with_context(damaged)?;
        if file.kind == LEFT_OUT {
            // An error only if the contract no longer ignores it.
            let why = "the contract ignored it when it was recorded: record again";
            tree.errors.push((name, why.to_string()));
            continue;
        }
        let entry = if file.kind == DELETED {
            None
        } else {
            let kind = kind(file).with_context(damaged)?;
            let at = home.0.join(i.to_string());
            if kind == Kind::File {
                std::fs::write(&at, content)
                    .with_context(|| format!("cannot write {}", at.display()))?;
            }
            let before = tree.input.as_ref().and_then(|after| after.entry.as_ref());
            let mode = match (&name, &file.mode, before) {
                (Name::Input(_), None, Some(before)) => Some(before.mode),
                _ => modes.read(&kind, file.mode.as_deref()),
            };
            Some(Entry {
                mode: mode.with_context(damaged)?,
                kind,
                at,
            })
        };
        match (name, entry) {
            (Name::Input(_), entry) => {
                // Read from the case before: the recording only has it when the original edited it.
                let after = tree.input.as_mut().with_context(damaged)?;
                after.entry = entry;
                after.edited = true;
            }
            (name, Some(entry)) => {
                tree.entries.insert(name, entry);
            }
            (_, None) => bail!(damaged()),
        }
    }
    tree.kept.push(home);
    Ok(())
}

fn kind(file: &FileEntry) -> Option<Kind> {
    const SPECIAL: [&str; 4] = ["a pipe", "a socket", "a device", "a special file"];
    match file.kind.as_str() {
        "file" => Some(Kind::File),
        "dir" => Some(Kind::Dir),
        "link" => Some(Kind::Link(PathBuf::from(file.target.as_ref()?))),
        other => SPECIAL
            .into_iter()
            .find(|name| *name == other)
            .map(Kind::Special),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_come_back() {
        let input = Path::new("in.csv");
        for (written, found) in [
            ("{}", Name::Input(input.to_path_buf())),
            ("{out}/..", Name::Out(PathBuf::new())),
            ("{out}", Name::Out(PathBuf::from("out"))),
            (
                "{out}/a/b.json",
                Name::Out(Path::new("out").join("a").join("b.json")),
            ),
            ("{out}/..a", Name::Out(Path::new("out").join("..a"))),
            ("{out}/../out.log", Name::Out(PathBuf::from("out.log"))),
            (
                "report/día 1.html",
                Name::Listed(Path::new("report").join("día 1.html")),
            ),
        ] {
            assert_eq!(name(written, Some(input)).as_ref(), Some(&found));
            assert_eq!(path(&found).unwrap(), written);
        }
        assert!(name("{}", None).is_none());
    }

    #[test]
    fn permissions_of_a_new_file_follow_the_machine() {
        let here = Modes {
            file: 0o644,
            dir: 0o755,
        };
        let there = Modes {
            file: 0o664,
            dir: 0o775,
        };
        let moved = |kind: Kind, mode: u32| {
            let written = here.write(&kind, mode);
            assert_eq!(here.read(&kind, written.as_deref()), Some(mode));
            there.read(&kind, written.as_deref()).unwrap()
        };
        assert_eq!(moved(Kind::File, 0o644), 0o664);
        assert_eq!(moved(Kind::File, 0o755), 0o775);
        assert_eq!(moved(Kind::File, 0o600), 0o600);
        assert_eq!(moved(Kind::Dir, 0o755), 0o775);
        assert_eq!(moved(Kind::Dir, 0o700), 0o700);
    }
}
