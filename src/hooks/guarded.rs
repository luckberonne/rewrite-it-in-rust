//! What a pinned unit may not touch, and the check of each tool call against it.

use super::shell;
use serde_json::Value;
use std::path::{Component, Path, PathBuf};

/// Files only the tool writes, or that judge the port.
const FIXED: &[&str] = &[
    "riir.toml",
    "riir-known.toml",
    "riir.migrate.toml",
    "riir.ported.toml",
];

#[derive(Debug, Default)]
pub struct Protected {
    /// Not even a new file may be added in these folders' place: exact files and folders of the original.
    pub frozen: Vec<PathBuf>,
    /// Corpus folders: cases may be added, none changed or removed.
    pub append_only: Vec<PathBuf>,
}

/// `a/./b/../c` as `a/c`, without asking the disk (the file may not exist yet).
pub fn normalize(p: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

pub fn resolve(cwd: &Path, name: &str) -> PathBuf {
    normalize(&cwd.join(name))
}

/// What the contract names: the corpus, the recording, the original's files, the known failures.
pub fn load(root: &Path) -> Protected {
    let mut p = Protected::default();
    p.frozen
        .extend(FIXED.iter().map(|f| normalize(&root.join(f))));
    let contract = root.join(crate::contract::FILE);
    if let Ok(o) = crate::contract::load(&contract) {
        for i in &o.inputs {
            let path = normalize(&root.join(i));
            if path.is_dir() {
                p.append_only.push(path);
            } else {
                p.frozen.push(path);
            }
        }
        let named = o.old_recorded.iter().chain(&o.old_sources);
        p.frozen.extend(named.map(|f| normalize(&root.join(f))));
        for word in o.old.split_whitespace() {
            let path = normalize(&root.join(word));
            if word != "{}" && !word.starts_with('-') && path.exists() {
                p.frozen.push(path);
            }
        }
    }
    if let Ok(text) = std::fs::read_to_string(&contract)
        && let Ok(raw) = crate::contract::raw(&text)
        && let Some(original) = raw.gate.original
    {
        p.frozen.push(normalize(&root.join(original)));
    }
    p
}

impl Protected {
    /// Is `path` one of the frozen files, or inside a frozen folder?
    pub fn freezes(&self, path: &Path) -> bool {
        self.frozen.iter().any(|f| path.starts_with(f))
    }

    pub fn in_corpus(&self, path: &Path) -> bool {
        self.append_only.iter().any(|d| path.starts_with(d))
    }
}

/// Why this tool call must not run, or `None`.
pub fn pre_tool_use(input: &Value, root: &Path, cwd: &Path) -> Option<String> {
    let protected = load(root);
    let tool = input["tool_name"].as_str()?;
    let args = &input["tool_input"];
    match tool {
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            let name = args["file_path"]
                .as_str()
                .or_else(|| args["notebook_path"].as_str())?;
            let path = resolve(cwd, name);
            file_write(&protected, &path, tool == "Write", name)
        }
        "Bash" => shell::verdict(args["command"].as_str()?, cwd, &protected),
        _ => None,
    }
}

fn file_write(p: &Protected, path: &Path, creates: bool, shown: &str) -> Option<String> {
    if p.freezes(path) {
        return Some(format!(
            "{shown} judges the port or is the original: it is frozen while a unit is pinned. If a case is wrong or a difference should be accepted, stop and ask the person (`cargo riir next --resume` lists the rules)."
        ));
    }
    if p.in_corpus(path) && !(creates && !path.exists()) {
        return Some(format!(
            "{shown} is a pinned case: cases can be added here, never changed or removed. Add a new file instead."
        ));
    }
    None
}
