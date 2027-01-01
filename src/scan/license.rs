//! Under which licence the code being ported is published: it limits what the port may be.
//!
//! This reports what the project says. It does not judge compatibility, and it is not legal advice.

use serde::Serialize;
use std::collections::BTreeSet;
use std::path::{Component, Path};

/// The licence of the scanned project, as far as its files say.
#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct License {
    /// SPDX identifiers or expressions; empty when the files were found but not recognized.
    pub ids: Vec<String>,
    /// Where it was read, relative to the scanned folder.
    pub files: Vec<String>,
}

impl License {
    /// One sentence on the licence and on what it means for a port.
    pub fn sentence(license: Option<&Self>) -> String {
        let found = match license {
            None => "No licence found".to_string(),
            Some(l) if l.ids.is_empty() => {
                format!("Licence in {} not recognized", l.files.join(", "))
            }
            Some(l) => format!(
                "Original licence: {} ({})",
                l.ids.join(", "),
                l.files.join(", ")
            ),
        };
        format!(
            "{found}. A port may count as a derivative work of the original: settle which licence \
the new code can have before starting (not legal advice)."
        )
    }
}

/// The identifier in a `SPDX-License-Identifier:` comment near the top of a source file.
pub(super) fn header(content: &str) -> Option<String> {
    let line = content
        .lines()
        .take(8)
        .find_map(|l| l.split_once("SPDX-License-Identifier:"))?
        .1;
    let id = line
        .trim()
        .trim_end_matches("*/")
        .trim_end_matches("-->")
        .trim();
    let plain = |c: char| c.is_ascii_alphanumeric() || " .-+()".contains(c);
    (!id.is_empty() && id.len() <= 80 && id.chars().all(plain)).then(|| id.to_string())
}

/// Which licence a licence text is, by the words that only it has.
fn identify(text: &str) -> Option<String> {
    if let Some(id) = header(text) {
        return Some(id);
    }
    let text = text
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
        .to_lowercase();
    // The GPL texts mention each other: the one named first is the licence. Others, such as the MPL,
    // name them far from the start.
    const START: usize = 400;
    let gnu = [
        ("gnu affero general public license", "AGPL"),
        ("gnu lesser general public license", "LGPL"),
        ("gnu library general public license", "LGPL"),
        ("gnu general public license", "GPL"),
    ]
    .iter()
    .filter_map(|&(title, id)| Some((text.find(title)?, id)))
    .min()
    .filter(|(at, _)| *at < START);
    if let Some((at, id)) = gnu {
        let version = text[at..]
            .split_once("version ")?
            .1
            .split(|c: char| !c.is_ascii_digit() && c != '.')
            .next()?
            .trim_end_matches('.');
        return match version {
            "2" if id == "LGPL" => Some("LGPL-2.0".to_string()),
            "2" | "3" => Some(format!("{id}-{version}.0")),
            "2.1" => Some(format!("{id}-2.1")),
            _ => None,
        };
    }
    let has = |phrase: &str| text.contains(phrase);
    let id = if has("python software foundation license version 2") {
        // It quotes others: the one of Python has the terms of BeOpen, CWI and the ISC too.
        if has("beopen.com license") {
            "Python-2.0"
        } else {
            "PSF-2.0"
        }
    } else if has("eclipse public license") && has("v 2.0") {
        "EPL-2.0"
    } else if has("eclipse public license") && has("v 1.0") {
        "EPL-1.0"
    } else if has("the artistic license 2.0") {
        "Artistic-2.0"
    } else if has("mozilla public license") && has("2.0") {
        "MPL-2.0"
    } else if has("apache license") && has("version 2.0") {
        "Apache-2.0"
    } else if has("permission is hereby granted, free of charge") {
        if has("boost software license") {
            "BSL-1.0"
        } else {
            "MIT"
        }
    } else if has("boost software license") {
        "BSL-1.0"
    } else if has("redistribution and use in source and binary forms") {
        if has("all advertising materials") {
            "BSD-4-Clause"
        } else if has("neither the name") || has("may not be used to endorse") {
            "BSD-3-Clause"
        } else {
            "BSD-2-Clause"
        }
    } else if has("permission to use, copy, modify, and/or distribute this software")
        || has("permission to use, copy, modify, and distribute this software for any purpose")
    {
        if has("provided that the above copyright notice") {
            "ISC"
        } else {
            "0BSD"
        }
    } else if has("free and unencumbered software released into the public domain") {
        "Unlicense"
    } else if has("altered source versions must be plainly marked") {
        "Zlib"
    } else if has("cc0 1.0 universal") {
        "CC0-1.0"
    } else {
        return None;
    };
    Some(id.to_string())
}

/// What a package manifest declares.
fn declared(name: &str, content: &str) -> Vec<String> {
    let found: Vec<String> = match name {
        "package.json" | "composer.json" => {
            let value: serde_json::Value = serde_json::from_str(content).unwrap_or_default();
            match &value["license"] {
                serde_json::Value::Array(all) => all
                    .iter()
                    .filter_map(|v| v.as_str().map(String::from))
                    .collect(),
                one => one.as_str().map(String::from).into_iter().collect(),
            }
        }
        "Cargo.toml" | "pyproject.toml" => {
            let table: toml::Table = toml::from_str(content).unwrap_or_default();
            let package = table.get("package").or_else(|| table.get("project"));
            let license = package
                .and_then(|p| p.get("license"))
                .or_else(|| table.get("workspace")?.get("package")?.get("license"));
            license
                .and_then(|l| l.as_str().or_else(|| l.get("text")?.as_str()))
                .map(String::from)
                .into_iter()
                .collect()
        }
        _ => Vec::new(),
    };
    // Some put the whole text in the field, and npm uses it to point at a file.
    found
        .into_iter()
        .filter(|id| id.len() <= 80 && !id.contains('\n') && !id.starts_with("SEE LICENSE"))
        .collect()
}

pub(super) fn is_license_file(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let stem = name.split(['.', '-', '_']).next().unwrap_or_default();
    matches!(stem, "license" | "licence" | "copying" | "unlicense")
        // `LICENSE-3RD-PARTY` is about somebody else's code.
        && !["third", "3rd", "vendor"].iter().any(|w| name.contains(w))
}

pub(super) fn read(path: &Path) -> Option<String> {
    const MAX: u64 = 200_000;
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// The licence files and declarations directly in `dir`.
fn in_folder(dir: &Path, prefix: &str) -> Option<License> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .ok()?
        .filter_map(|e| Some(e.ok()?.file_name().to_string_lossy().into_owned()))
        .collect();
    names.sort();

    let mut declared_ids = BTreeSet::new();
    let mut text_ids = BTreeSet::new();
    let mut files = Vec::new();
    for name in &names {
        if is_license_file(name) {
            let Some(text) = read(&dir.join(name)) else {
                continue;
            };
            text_ids.extend(identify(&text));
            files.push(format!("{prefix}{name}"));
        } else if matches!(
            name.as_str(),
            "package.json" | "composer.json" | "Cargo.toml" | "pyproject.toml"
        ) {
            let Some(content) = read(&dir.join(name)) else {
                continue;
            };
            let ids = declared(name, &content);
            if !ids.is_empty() {
                declared_ids.extend(ids);
                files.push(format!("{prefix}{name}"));
            }
        } else if name == "LICENSES" {
            // The REUSE layout: each file is named after its identifier.
            for entry in std::fs::read_dir(dir.join(name)).ok()?.flatten() {
                let file = entry.file_name().to_string_lossy().into_owned();
                if let Some(id) = file.strip_suffix(".txt") {
                    text_ids.insert(id.to_string());
                    files.push(format!("{prefix}LICENSES/{file}"));
                }
            }
        }
    }
    files.sort();
    // A declaration such as `MIT OR Apache-2.0` says how the texts combine; a text it does not
    // name is still reported.
    text_ids.retain(|id| {
        !declared_ids
            .iter()
            .any(|d: &String| d.contains(id.as_str()))
    });
    let ids: Vec<String> = declared_ids.into_iter().chain(text_ids).collect();
    (!files.is_empty()).then_some(License { ids, files })
}

/// The licence in the frozen copy of the original (`[gate] original`): the code that is ported is
/// there, and often the licence with it and nowhere else.
fn of_the_original(root: &Path) -> Option<License> {
    let text = read(&root.join(crate::contract::FILE))?;
    let original = crate::contract::raw(&text).ok()?.gate.original?;
    // Only a folder of this project.
    let mut prefix = String::new();
    for part in original.components() {
        match part {
            Component::Normal(name) => {
                prefix.push_str(&name.to_string_lossy());
                prefix.push('/');
            }
            Component::CurDir => {}
            _ => return None,
        }
    }
    in_folder(&root.join(&original), &prefix)
}

/// Looks in the scanned folder, then in the original's, then up to the root of its repository, then at the source headers.
pub(super) fn detect(root: &Path, headers: BTreeSet<String>) -> Option<License> {
    if let Some(found) = in_folder(root, "").or_else(|| of_the_original(root)) {
        return Some(found);
    }
    let repository = root.ancestors().find(|a| a.join(".git").exists());
    if let Some(repository) = repository {
        let mut prefix = String::new();
        for dir in root.ancestors().skip(1) {
            if !dir.starts_with(repository) {
                break;
            }
            prefix.push_str("../");
            if let Some(found) = in_folder(dir, &prefix) {
                return Some(found);
            }
        }
    }
    (!headers.is_empty()).then(|| License {
        ids: headers.into_iter().collect(),
        files: vec!["source file headers".to_string()],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_told_apart() {
        for (text, id) in [
            (
                "GNU GENERAL PUBLIC LICENSE\n  Version 3, 29 June 2007\n… use the GNU Lesser General Public License",
                "GPL-3.0",
            ),
            ("GNU GENERAL PUBLIC LICENSE Version 2, June 1991", "GPL-2.0"),
            (
                "GNU LESSER GENERAL PUBLIC LICENSE Version 2.1 … GNU General Public License",
                "LGPL-2.1",
            ),
            ("GNU AFFERO GENERAL PUBLIC LICENSE Version 3", "AGPL-3.0"),
            ("Apache License\n Version 2.0, January 2004", "Apache-2.0"),
            (
                "Permission is hereby granted, free of\ncharge, to any person",
                "MIT",
            ),
            (
                "Redistribution and use in source and binary forms … Neither the name of",
                "BSD-3-Clause",
            ),
            (
                "Redistribution and use in source and binary forms, with",
                "BSD-2-Clause",
            ),
            ("Mozilla Public License Version 2.0", "MPL-2.0"),
            ("Eclipse Public License - v 1.0", "EPL-1.0"),
            ("Eclipse Public License - v 2.0", "EPL-2.0"),
            ("The Artistic License 2.0", "Artistic-2.0"),
            (
                "PYTHON SOFTWARE FOUNDATION LICENSE VERSION 2 … BEOPEN.COM LICENSE AGREEMENT … Permission to \
                 use, copy, modify, and/or distribute this software for any purpose",
                "Python-2.0",
            ),
            (
                "// SPDX-License-Identifier: MIT OR Apache-2.0",
                "MIT OR Apache-2.0",
            ),
        ] {
            assert_eq!(identify(text).as_deref(), Some(id), "{text}");
        }
        let mpl = format!(
            "Mozilla Public License Version 2.0 {} \"Secondary License\" means either the GNU General \
             Public License, Version 2.0, or",
            "1.1. means each individual or legal entity ".repeat(20)
        );
        assert_eq!(identify(&mpl).as_deref(), Some("MPL-2.0"));
        assert_eq!(identify("All rights reserved."), None);
        assert_eq!(identify("GNU General Public License"), None);
    }

    #[test]
    fn headers_drop_the_comment_closer_and_ignore_code() {
        assert_eq!(
            header("/* SPDX-License-Identifier: GPL-2.0 */\n").as_deref(),
            Some("GPL-2.0")
        );
        assert_eq!(header("s = 'SPDX-License-Identifier:' + x\n"), None);
    }

    #[test]
    fn only_the_project_s_own_licence_files_count() {
        assert!(is_license_file("LICENSE-MIT"));
        assert!(is_license_file("COPYING.LESSER"));
        assert!(!is_license_file("LICENSE-3RD-PARTY.md"));
        assert!(!is_license_file("licenses.py"));
    }
}
