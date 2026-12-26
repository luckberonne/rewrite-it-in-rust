//! What builds the driver in Rust (`cargo riir driver rust`). Its text is compared as that of the
//! other drivers, but the contract names the program and not the file: a line of a `Cargo.toml`, or
//! another crate with a binary of that name, puts another text behind the same command.

use super::Verdict;
use super::base::Source;
use super::git::{Snapshot, git};
use super::used::PROGRAMS;
use crate::contract::File;
use crate::scan::{is_rust_driver, runs_rust_driver};
use anyhow::Result;
use std::collections::BTreeSet;
use std::path::Path;
use toml::{Table, Value};

pub(super) fn compare(source: &Source, dir: &Path, base: &File, out: &mut Verdict) -> Result<()> {
    let Source::Git(snapshot, _) = source else {
        return Ok(());
    };
    if !base.diff.new.as_deref().is_some_and(runs_rust_driver) {
        return Ok(());
    }
    let before = makers(&snapshot.own_files()?, &|rel| text_at(snapshot, rel));
    let listed = git(dir, &["ls-files", "-c", "-o", "--exclude-standard", "-z"])?;
    let listed = String::from_utf8_lossy(&listed.stdout).into_owned();
    let files: BTreeSet<String> = listed
        .split('\0')
        .filter(|f| !f.is_empty() && dir.join(f).is_file())
        .map(str::to_string)
        .collect();
    let files: Vec<String> = files.into_iter().collect();
    let now = makers(&files, &|rel| {
        std::fs::read_to_string(dir.join(rel)).unwrap_or_default()
    });
    if before != now {
        let list = |all: &BTreeSet<String>| all.iter().cloned().collect::<Vec<_>>().join(", ");
        out.review(
            PROGRAMS,
            format!(
                "what builds the driver riir_call was `{}` and is `{}`: it judges the port",
                list(&before),
                list(&now)
            ),
        );
    }
    Ok(())
}

fn text_at(snapshot: &Snapshot, rel: &str) -> String {
    let held = snapshot.read(Path::new(rel)).ok().flatten();
    String::from_utf8_lossy(&held.unwrap_or_default()).into_owned()
}

/// Every way in which the crates among `files` build a program of that name.
fn makers(files: &[String], read: &dyn Fn(&str) -> String) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    for rel in files {
        let path = rel.strip_suffix(".rs").unwrap_or_default();
        let path = path.strip_suffix("/main").unwrap_or(path);
        // Cargo builds these with no line about them.
        if let Some((folder, name)) = path.rsplit_once('/')
            && is_rust_driver(name)
            && ["src/bin", "examples"]
                .iter()
                .any(|f| folder == *f || folder.ends_with(&format!("/{f}")))
        {
            found.insert(rel.clone());
        }
        if rel.rsplit('/').next() == Some("Cargo.toml") {
            let Ok(manifest) = read(rel).parse::<Table>() else {
                continue;
            };
            named_in(&manifest, rel, &mut found);
        }
    }
    found
}

fn named_in(manifest: &Table, rel: &str, found: &mut BTreeSet<String>) {
    let name = |t: &Value| {
        let name = t.get("name").and_then(Value::as_str);
        name.is_some_and(is_rust_driver)
    };
    if manifest.get("package").is_some_and(name) {
        found.insert(format!("the package of {rel}"));
    }
    for kind in ["bin", "example"] {
        let all = manifest.get(kind).and_then(Value::as_array);
        for target in all.into_iter().flatten().filter(|t| name(t)) {
            let path = target.get("path").and_then(Value::as_str);
            found.insert(format!("{} in {rel}", path.unwrap_or("its default path")));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::makers;

    fn found(files: &[(&str, &str)]) -> String {
        let names: Vec<String> = files.iter().map(|(n, _)| (*n).to_string()).collect();
        let read = |rel: &str| {
            let one = files.iter().find(|(n, _)| *n == rel);
            one.map(|(_, text)| (*text).to_string()).unwrap_or_default()
        };
        makers(&names, &read)
            .into_iter()
            .collect::<Vec<_>>()
            .join("; ")
    }

    #[test]
    fn every_way_to_build_it() {
        let bin = "[[bin]]\nname = 'riir_call'\npath = 'drivers/riir_call.rs'\n";
        for (files, shown) in [
            (
                vec![("Cargo.toml", bin)],
                "drivers/riir_call.rs in Cargo.toml",
            ),
            (
                vec![("port/Cargo.toml", "[[bin]]\nname = 'riir-call'\n")],
                "its default path in port/Cargo.toml",
            ),
            (vec![("src/bin/riir_call.rs", "")], "src/bin/riir_call.rs"),
            (
                vec![("x/src/bin/riir_call/main.rs", "")],
                "x/src/bin/riir_call/main.rs",
            ),
            (
                vec![("z/Cargo.toml", "[package]\nname = 'riir_call'\n")],
                "the package of z/Cargo.toml",
            ),
            (
                vec![
                    ("Cargo.toml", "[[bin]]\nname = 'tool'\npath = 'a.rs'\n"),
                    ("drivers/riir_call.rs", ""),
                ],
                "",
            ),
        ] {
            assert_eq!(found(&files), shown);
        }
    }
}
