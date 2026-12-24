//! Files whose bytes on disk are not the bytes git stores: line endings, LFS pointers and other
//! filters. No filter is run: it is a program from the local configuration.

use super::Compared;
use crate::guard::git::{Snapshot, Tracked, piped, piped_with};
use crate::guard::same_content;
use anyhow::{Result, bail};
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::UNIX_EPOCH;

/// The first line of what Git LFS stores in place of a file.
const POINTER: &[u8] = b"version https://git-lfs.github.com/spec/v1\n";

/// Judge the files whose blob id is not the base's, one repository at a time.
pub(super) fn judge<'a>(
    dir: &Path,
    differ: &[&'a Tracked<'a>],
    out: &mut Compared<'a>,
) -> Result<()> {
    for group in differ.chunk_by(|a, b| std::ptr::eq(a.repo, b.repo)) {
        let repo = group[0].repo;
        let ids: Vec<&str> = group.iter().map(|f| f.id.as_str()).collect();
        let stored = repo.blobs(&ids)?;
        let mut left = Vec::new();
        for (file, was) in group.iter().zip(stored) {
            let Ok(now) = std::fs::read(dir.join(&file.path)) else {
                out.gone.push(*file);
                continue;
            };
            if same_content(&was, &now) {
                continue;
            }
            // A pointer says what the file must be, so nothing else needs asking.
            if !was.starts_with(POINTER) {
                left.push(*file);
            } else if !is_of(&was, &now) {
                out.edited(&file.path);
            }
        }
        if !left.is_empty() {
            by_index(dir, repo, &left, out)?;
        }
    }
    Ok(())
}

/// Whether `bytes` are the file that the LFS pointer stands for.
fn is_of(pointer: &[u8], bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(pointer);
    let field = |key: &str| text.lines().find_map(|l| l.strip_prefix(key));
    field("size ").is_some_and(|size| size.parse() == Ok(bytes.len()))
        && field("oid sha256:") == Some(crate::sha256::sha256(bytes).as_str())
}

/// What git's index noted of a file when it last found it to be the blob it names.
struct Entry {
    id: String,
    /// Seconds and nanoseconds.
    mtime: (u64, u32),
    size: u64,
}

impl Entry {
    /// Whether the file on disk has the size and the time of the last change noted.
    fn untouched(&self, path: &Path) -> bool {
        let Ok(found) = std::fs::metadata(path) else {
            return false;
        };
        let Some(time) = found
            .modified()
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        else {
            return false;
        };
        let (seconds, nanos) = self.mtime;
        // The index keeps 32 bits of each; a git built without nanoseconds writes 0.
        found.len() & u64::from(u32::MAX) == self.size
            && time.as_secs() & u64::from(u32::MAX) == seconds
            && (nanos == 0 || time.subsec_nanos() == nanos)
    }
}

/// A file under a configured filter cannot be compared without running it. It is edited when
/// git's index does not have the base's blob for it, and it is not taken for untouched when it
/// was written since git noted it.
fn by_index<'a>(
    dir: &Path,
    repo: &Snapshot,
    files: &[&'a Tracked<'a>],
    out: &mut Compared<'a>,
) -> Result<()> {
    let filtered = under_filter(repo, files)?;
    let index = if filtered.is_empty() {
        HashMap::new()
    } else {
        index_of(repo)?
    };
    for file in files {
        let shown = file.path.display();
        let noted = filtered
            .contains(file.spot.as_str())
            .then(|| index.get(&file.spot))
            .flatten()
            .filter(|entry| entry.id == file.id);
        match noted {
            None => out.edited(&file.path),
            Some(entry) if entry.untouched(&dir.join(&file.path)) => out.unknown.push((
                file.path.clone(),
                format!("{shown}: under a git filter, so it was not compared"),
            )),
            Some(_) => {
                out.unrecorded.push(file.path.clone());
                out.changed.push((
                file.path.clone(),
                format!(
                    "{shown} is under a git filter and was written since git checked it out, so it could not be compared (`git status` records it again if it holds the same)"
                ),
                ));
            }
        }
    }
    Ok(())
}

/// The paths that the base's attributes put under a filter which is configured here. They are
/// read from an index made of the base, which every git can do: the working tree's are not asked.
fn under_filter<'a>(repo: &Snapshot, files: &[&'a Tracked]) -> Result<HashSet<&'a str>> {
    let config = [
        "config",
        "--name-only",
        "--get-regexp",
        r"^filter\..*\.(clean|smudge|process)$",
    ];
    let names = piped(repo.top(), &config, Vec::new())?;
    let names = String::from_utf8_lossy(&names.stdout).into_owned();
    let configured: HashSet<&str> = names
        .lines()
        .filter_map(|l| l.strip_prefix("filter.")?.rsplit_once('.'))
        .map(|(name, _)| name)
        .collect();
    if configured.is_empty() {
        return Ok(HashSet::new());
    }
    let input: Vec<u8> = files
        .iter()
        .flat_map(|f| f.spot.bytes().chain([0]))
        .collect();
    let scratch = crate::diff::fresh_temp_dir()?;
    let index = scratch.0.join("index");
    let env = [("GIT_INDEX_FILE", index.as_os_str())];
    let read = ["read-tree", repo.commit()];
    if !piped_with(repo.top(), &read, Vec::new(), &env)?
        .status
        .success()
    {
        bail!("git could not read the attributes of the base");
    }
    let asked = ["check-attr", "--cached", "-z", "--stdin", "filter"];
    let found = piped_with(repo.top(), &asked, input, &env)?;
    if !found.status.success() {
        bail!("git could not say which files are under a filter");
    }
    let text = String::from_utf8_lossy(&found.stdout);
    let fields: Vec<&str> = text.split('\0').collect();
    let named: HashSet<&str> = fields
        .as_chunks::<3>()
        .0
        .iter()
        .filter(|c| configured.contains(c[2]))
        .map(|c| c[0])
        .collect();
    Ok(files
        .iter()
        .map(|f| f.spot.as_str())
        .filter(|spot| named.contains(spot))
        .collect())
}

/// What git's index has for each path. Reading it runs nothing.
fn index_of(repo: &Snapshot) -> Result<HashMap<String, Entry>> {
    let args = ["ls-files", "--stage", "--debug", "-z"];
    let out = piped(repo.top(), &args, Vec::new())?;
    if !out.status.success() {
        bail!("git could not read its index");
    }
    let text = String::from_utf8_lossy(&out.stdout);
    // Each NUL ends a path; the numbers about it come after, then the next entry's mode and id.
    let mut parts = text.split('\0');
    let mut head = parts.next().unwrap_or_default();
    let mut index = HashMap::new();
    for part in parts {
        let (numbers, next) = part
            .split_once("flags: ")
            .and_then(|(numbers, rest)| Some((numbers, rest.split_once('\n')?.1)))
            .unwrap_or((part, ""));
        let field = |key: &str| {
            let (_, rest) = numbers.split_once(key)?;
            rest.split_whitespace().next()
        };
        let mtime = field("mtime: ")
            .and_then(|t| t.split_once(':'))
            .and_then(|(s, n)| Some((s.parse().ok()?, n.parse().ok()?)));
        let size = field("size: ").and_then(|n| n.parse().ok());
        if let Some((meta, path)) = head.split_once('\t')
            && let Some(id) = meta.split(' ').nth(1)
            && let (Some(mtime), Some(size)) = (mtime, size)
        {
            let id = id.to_string();
            index.insert(path.to_string(), Entry { id, mtime, size });
        }
        head = next;
    }
    Ok(index)
}
