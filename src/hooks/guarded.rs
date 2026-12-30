//! What a pinned unit may not touch, and the check of each tool call against it.

use super::shell;
use serde_json::Value;
use std::borrow::Cow;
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
    /// The folder of the project.
    pub root: PathBuf,
    /// Not even a new file may be added in these folders' place: exact files and folders of the original.
    pub frozen: Vec<PathBuf>,
    /// Corpus folders: cases may be added, none changed or removed.
    pub append_only: Vec<PathBuf>,
    /// How a script would name them: by file name and by path from the project, for `python3 -c`.
    pub names: Vec<String>,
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

/// The real place of `path`: symlinks followed as far as the path exists. A link to `riir.toml` is
/// `riir.toml`; a file that is not there yet is judged by the folder it would be in.
pub fn real(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut head = path;
    loop {
        if let Ok(done) = head.canonicalize() {
            return rest.iter().rev().fold(done, |acc, part| acc.join(part));
        }
        match (head.parent(), head.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name.to_os_string());
                head = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// `name` as the shell would see it from `cwd`: `~` and `$PWD` filled in, `..` and links resolved.
pub fn resolve(cwd: &Path, name: &str) -> PathBuf {
    let home = std::env::var("HOME").unwrap_or_default();
    let name = if let Some(rest) = name.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else if let Some(rest) = name
        .strip_prefix("$PWD/")
        .or_else(|| name.strip_prefix("${PWD}/"))
    {
        format!("{}/{rest}", cwd.display())
    } else {
        name.to_string()
    };
    real(&normalize(&cwd.join(name)))
}

fn under(root: &Path, f: impl AsRef<Path>) -> PathBuf {
    real(&normalize(&root.join(f)))
}

/// What the contract names: the corpus, the recording, the original's files, the known failures.
pub fn load(root: &Path) -> Protected {
    let mut p = Protected {
        root: real(root),
        ..Protected::default()
    };
    p.frozen.extend(FIXED.iter().map(|f| under(root, f)));
    let contract = root.join(crate::contract::FILE);
    if let Ok(o) = crate::contract::load(&contract) {
        for i in &o.inputs {
            let path = under(root, i);
            if path.is_dir() {
                p.append_only.push(path);
            } else {
                p.frozen.push(path);
            }
        }
        let named = o.old_recorded.iter().chain(&o.old_sources);
        p.frozen.extend(named.map(|f| under(root, f)));
        for word in o.old.split_whitespace() {
            let path = under(root, word);
            if word != "{}" && !word.starts_with('-') && path.exists() {
                p.frozen.push(path);
            }
        }
    }
    if let Ok(text) = std::fs::read_to_string(&contract)
        && let Ok(raw) = crate::contract::raw(&text)
        && let Some(original) = raw.gate.original
    {
        p.frozen.push(under(root, original));
    }
    p.names = p.names_in(root);
    p
}

impl Protected {
    fn names_in(&self, root: &Path) -> Vec<String> {
        let top = real(root);
        let mut names = Vec::new();
        for path in self.frozen.iter().chain(&self.append_only) {
            let shown = path.strip_prefix(&top).unwrap_or(path);
            names.push(shown.to_string_lossy().replace('\\', "/"));
            if let Some(file) = path
                .file_name()
                .filter(|_| !self.append_only.contains(path))
            {
                names.push(file.to_string_lossy().into_owned());
            }
        }
        names.retain(|n| !n.is_empty());
        names.sort();
        names.dedup();
        names
    }

    /// Is `path` a folder (or the project) that holds something protected? Deleting it deletes that.
    pub fn holds(&self, path: &Path) -> bool {
        self.frozen
            .iter()
            .chain(&self.append_only)
            .any(|f| f.starts_with(path))
    }

    /// Is `path` one of the frozen files, or inside a frozen folder?
    pub fn freezes(&self, path: &Path) -> bool {
        self.frozen.iter().any(|f| path.starts_with(f))
    }

    pub fn in_corpus(&self, path: &Path) -> bool {
        self.append_only.iter().any(|d| path.starts_with(d))
    }
}

/// What only the tool writes: what passed, what was reopened, what is ported.
const STATE: &[&str] = &["riir.migrate.toml", "riir.ported.toml"];

/// Why a write to one of them is refused while nothing is pinned.
pub const BY_THE_TOOL: &str = "riir.migrate.toml and riir.ported.toml say what passed and what is ported, and only `cargo riir` writes them: use its commands, or ask the person. Committing them is fine";

/// With nothing pinned the rules can be edited: only the state files and the person's steps are kept.
pub fn idle(input: &Value, root: &Path, cwd: &Path) -> Option<String> {
    let mut state = Protected {
        root: real(root),
        frozen: STATE.iter().map(|f| under(root, f)).collect(),
        ..Protected::default()
    };
    state.names = state.names_in(root);
    let args = &input["tool_input"];
    match input["tool_name"].as_str()? {
        "Edit" | "Write" | "MultiEdit" | "NotebookEdit" => {
            let name = args["file_path"]
                .as_str()
                .or_else(|| args["notebook_path"].as_str())?;
            state
                .freezes(&resolve(cwd, name))
                .then(|| BY_THE_TOOL.to_string())
        }
        "Bash" | "PowerShell" => shell::persons_only(&command(input)?, cwd, &state),
        _ => None,
    }
}

/// The command of a tool that runs one, as a line of `sh`.
fn command(input: &Value) -> Option<Cow<'_, str>> {
    let command = input["tool_input"]["command"].as_str()?;
    Some(if input["tool_name"] == "PowerShell" {
        super::powershell::as_sh(command).into()
    } else {
        command.into()
    })
}

/// Where this tool call goes, besides the folder of the session.
pub fn reaches(input: &Value, cwd: &Path) -> Vec<PathBuf> {
    let args = &input["tool_input"];
    let file = args["file_path"]
        .as_str()
        .or_else(|| args["notebook_path"].as_str());
    let mut found = vec![cwd.to_path_buf()];
    match (input["tool_name"].as_str(), file) {
        (Some("Bash" | "PowerShell"), _) => {
            if let Some(command) = command(input) {
                found.extend(shell::reaches(&command, cwd));
            }
        }
        (_, Some(name)) => found.push(resolve(cwd, name)),
        _ => {}
    }
    found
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
        "Bash" | "PowerShell" => shell::verdict(&command(input)?, cwd, &protected),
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
