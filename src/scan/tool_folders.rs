//! Folders of tools: what is in `tools/` or `drivers/` at the root of a project works on the
//! program and is not part of it, when nothing outside the folder names it.

use super::read::FileRec;
use std::path::Path;

pub(super) const TOOL: &str = "in a folder of tools that riir.toml does not run as the program and that nothing outside names";

/// Folders at the root of a project that hold what works on a program, not the program.
const FOLDERS: [&str; 6] = [
    "corpus",
    "driver",
    "drivers",
    "generators",
    "harness",
    "tools",
];

/// Which of those folders are no part of the program: none that `holds` it, and no file outside
/// the folder names it, as an import or a path would.
pub(super) fn unused(
    root: &Path,
    files: &[FileRec],
    holds: &dyn Fn(&str) -> bool,
) -> Vec<&'static str> {
    let inside = |file: &str, folder: &str| {
        file.strip_prefix(folder)
            .is_some_and(|rest| rest.starts_with('/'))
    };
    let mut tools: Vec<&str> = FOLDERS
        .into_iter()
        .filter(|t| files.iter().any(|f| inside(&f.rel, t)) && !holds(t))
        .collect();
    // A migration that already has a unit there goes on with it.
    let state = std::fs::read(root.join("riir.migrate.toml")).unwrap_or_default();
    let state = String::from_utf8_lossy(&state);
    tools.retain(|t| !names_folder(&state, t));
    for f in files {
        if tools.is_empty() {
            break;
        }
        let text = std::fs::read(root.join(&f.rel)).unwrap_or_default();
        let text = String::from_utf8_lossy(&text);
        tools.retain(|t| inside(&f.rel, t) || !names_folder(&text, t));
    }
    tools
}

/// `from tools import x`, `tools.x`, `require('../tools/x')`, `source tools/x.sh`, `'tools'`.
fn names_folder(text: &str, folder: &str) -> bool {
    let part = |c: char| c.is_alphanumeric() || c == '_';
    text.match_indices(folder).any(|(at, _)| {
        let before = &text[..at];
        let after = &text[at + folder.len()..];
        if before.ends_with(part) || after.starts_with(part) {
            return false;
        }
        let imported = ["from ", "import "].iter().any(|k| before.ends_with(k));
        let quoted = before.ends_with(['\'', '"']) && after.starts_with(['\'', '"']);
        // A full stop that ends a sentence is no path.
        let path = after.starts_with(['/', '\\'])
            || after.strip_prefix('.').is_some_and(|r| r.starts_with(part))
            || after.starts_with("::");
        imported || quoted || path
    })
}

#[cfg(test)]
mod tests {
    use super::names_folder;

    #[test]
    fn a_folder_is_named_by_an_import_or_a_path() {
        for text in [
            "from tools import x",
            "import tools.x",
            "tools.x()",
            "require('../tools/x')",
            "source tools/x.sh",
            "sys.path.append('tools')",
            "use tools::x;",
        ] {
            assert!(names_folder(text, "tools"), "{text}");
        }
        for text in [
            "# the best tools.",
            "mytools.x",
            "tools_dir = 1",
            "devtools/x",
        ] {
            assert!(!names_folder(text, "tools"), "{text}");
        }
    }
}
