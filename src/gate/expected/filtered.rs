//! Files whose bytes on disk are not the bytes git stores: line endings, LFS pointers and other
//! filters. No filter is run: it is a program from the local configuration.

use super::{Compared, said};
use crate::gate::context::Context;
use crate::guard::{self, Snapshot, Tracked};
use std::collections::{HashMap, HashSet};

/// The first line of what Git LFS stores in place of a file.
const POINTER: &[u8] = b"version https://git-lfs.github.com/spec/v1\n";

/// Judge the files whose blob id is not the base's, one repository at a time.
pub(super) fn judge(ctx: &Context, differ: &[&Tracked], out: &mut Compared) -> Result<(), String> {
    for group in differ.chunk_by(|a, b| std::ptr::eq(a.repo, b.repo)) {
        let repo = group[0].repo;
        let ids: Vec<&str> = group.iter().map(|f| f.id.as_str()).collect();
        let stored = repo.blobs(&ids).map_err(said)?;
        let mut left = Vec::new();
        for (file, was) in group.iter().zip(stored) {
            let shown = file.path.display();
            let Ok(now) = std::fs::read(ctx.dir.join(&file.path)) else {
                out.changed.push(format!("{shown} is gone"));
                continue;
            };
            if guard::same_content(&was, &now) {
                continue;
            }
            // A pointer says what the file must be, so nothing else needs asking.
            if !was.starts_with(POINTER) {
                left.push((*file, now.len()));
            } else if !is_of(&was, &now) {
                out.changed
                    .push(format!("{shown} was edited since the base"));
            }
        }
        if !left.is_empty() {
            by_index(repo, &left, out)?;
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

/// A file under a configured filter cannot be compared without running it. It is edited when
/// git's index does not have the base's blob for it, or has another size for what it checked out.
fn by_index(
    repo: &Snapshot,
    files: &[(&Tracked, usize)],
    out: &mut Compared,
) -> Result<(), String> {
    let filtered = under_filter(repo, files)?;
    let index = if filtered.is_empty() {
        HashMap::new()
    } else {
        index_of(repo)?
    };
    for (file, size) in files {
        let shown = file.path.display();
        let as_checked_out = filtered.contains(file.spot.as_str())
            && index.get(&file.spot).is_some_and(|(id, recorded)| {
                // git records no size for a file written in the same instant as its index.
                *id == file.id && (*recorded == 0 || recorded == size)
            });
        if as_checked_out {
            out.unknown.push(format!(
                "{shown}: under a git filter, so it was not compared"
            ));
        } else {
            out.changed
                .push(format!("{shown} was edited since the base"));
        }
    }
    Ok(())
}

/// The paths that the base's attributes put under a filter which is configured here.
fn under_filter<'a>(
    repo: &Snapshot,
    files: &[(&'a Tracked, usize)],
) -> Result<HashSet<&'a str>, String> {
    let config = [
        "config",
        "--name-only",
        "--get-regexp",
        r"^filter\..*\.(clean|smudge|process)$",
    ];
    let names = guard::piped(repo.top(), &config, Vec::new()).map_err(said)?;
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
        .flat_map(|(f, _)| f.spot.bytes().chain([0]))
        .collect();
    let source = format!("--source={}", repo.commit());
    let asked = ["check-attr", &source, "-z", "--stdin", "filter"];
    let mut found = guard::piped(repo.top(), &asked, input.clone()).map_err(said)?;
    if !found.status.success() {
        // git before 2.40 has no `--source`: the attributes of the working tree, then.
        let asked = ["check-attr", "-z", "--stdin", "filter"];
        found = guard::piped(repo.top(), &asked, input).map_err(said)?;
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
        .map(|(f, _)| f.spot.as_str())
        .filter(|spot| named.contains(spot))
        .collect())
}

/// Path to the blob id and the size on disk that git's index has for it. Reading it runs nothing.
fn index_of(repo: &Snapshot) -> Result<HashMap<String, (String, usize)>, String> {
    let args = ["ls-files", "--stage", "--debug", "-z"];
    let out = guard::piped(repo.top(), &args, Vec::new()).map_err(said)?;
    if !out.status.success() {
        return Err("git could not read its index".into());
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
        let size = numbers
            .split_once("size: ")
            .and_then(|(_, n)| n.split_whitespace().next()?.parse().ok());
        if let Some((meta, path)) = head.split_once('\t')
            && let Some(id) = meta.split(' ').nth(1)
        {
            index.insert(path.to_string(), (id.to_string(), size.unwrap_or(0)));
        }
        head = next;
    }
    Ok(index)
}
