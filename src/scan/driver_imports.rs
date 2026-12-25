//! What a driver imports from its own folder is part of the driver: `drivers/main.py` with
//! `drivers/utils_drv.py`. Only the plain imports of Python and JavaScript and file names written
//! whole are followed, and what is not followed stays counted as work.

use super::named_imports;
use regex::Regex;
use std::collections::{BTreeSet, HashSet};
use std::path::Path;
use std::sync::LazyLock;

static PYTHON: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*(?:from\s+\.?(\w[\w.]*)\s+import|(?:from\s+\.\s+)?import\s+(\w[\w., ]*))")
        .expect("a fixed pattern")
});
static SCRIPT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?:require\(|from\s+|import\s+)['"]\./([\w./-]+)['"]"#).expect("a fixed pattern")
});

/// A file named whole in a string: `runpy.run_path(os.path.join(here, 'utils_drv.py'))`.
static NAMED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"['"](?:\./)?([\w-]+\.(?:py|js|mjs|cjs|ts|sh|rb|pl))['"]"#)
        .expect("a fixed pattern")
});

/// Folders that are called after what judges: there, what is imported is judge too.
const FOLDERS: &[&str] = &[
    "drivers", "driver", "harness", "parity", "shim", "shims", "test", "testing", "tests",
];

fn folder(rel: &str) -> &str {
    rel.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// The files of the project that `rel` imports, or names, in its own folder.
fn imports(root: &Path, rel: &str, known: &HashSet<&str>) -> Vec<String> {
    let text = std::fs::read_to_string(root.join(rel)).unwrap_or_default();
    imports_in(&text, rel, known)
}

/// `imports` of a file whose text is at hand.
pub(super) fn imports_in(text: &str, rel: &str, known: &HashSet<&str>) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    if rel.ends_with(".py") {
        for c in PYTHON.captures_iter(text) {
            let found = c.get(1).or_else(|| c.get(2)).map_or("", |m| m.as_str());
            for one in found.split(',') {
                let module = one.split_whitespace().next().unwrap_or("");
                let path = module.replace('.', "/");
                names.extend([format!("{path}.py"), format!("{path}/__init__.py")]);
            }
        }
    } else {
        for c in SCRIPT.captures_iter(text) {
            let path = &c[1];
            names.extend(["", ".js", ".ts", ".mjs", "/index.js"].map(|end| format!("{path}{end}")));
        }
    }
    names.extend(NAMED.captures_iter(text).map(|c| c[1].to_string()));
    let dir = folder(rel);
    names
        .into_iter()
        .map(|n| {
            if dir.is_empty() {
                n
            } else {
                format!("{dir}/{n}")
            }
        })
        .filter(|n| n != rel && known.contains(n.as_str()))
        .collect()
}

/// What the helpers that are in a folder of judges import from it, and what that imports.
pub(super) fn reached(root: &Path, helpers: &[String], known: &HashSet<&str>) -> BTreeSet<String> {
    let in_judge_folder = |h: &&String| {
        folder(h)
            .split('/')
            .any(|part| FOLDERS.contains(&part.to_ascii_lowercase().as_str()))
    };
    let mut left: Vec<String> = helpers.iter().filter(in_judge_folder).cloned().collect();
    let mut found = BTreeSet::new();
    while let Some(file) = left.pop() {
        for next in imports(root, &file, known) {
            if !helpers.contains(&next) && found.insert(next.clone()) {
                left.push(next);
            }
        }
    }
    found
}

/// Of those, what nothing else in the project imports, from their folder or from another: that is
/// shared with the program, and stays work.
pub(super) fn only_theirs(root: &Path, helpers: &[String], known: &HashSet<&str>) -> Vec<String> {
    let mut theirs = reached(root, helpers, known);
    let others: Vec<(&str, Vec<String>)> = known
        .iter()
        .filter(|f| !helpers.iter().any(|h| h == *f) && !is_test(f))
        .map(|f| {
            let text = std::fs::read(root.join(f)).unwrap_or_default();
            let mut found = named_imports::targets(&named_imports::code(&text, f), f);
            // The plain form of the same folder, which a path of the whole project does not name.
            found.extend(imports(root, f, known));
            (*f, found)
        })
        .collect();
    loop {
        let shared: Vec<String> = theirs
            .iter()
            .filter(|t| {
                others.iter().any(|(f, found)| {
                    !theirs.contains(*f) && found.iter().any(|i| named_imports::names(i, t))
                })
            })
            .cloned()
            .collect();
        if shared.is_empty() {
            return theirs.into_iter().collect();
        }
        for f in shared {
            theirs.remove(&f);
        }
    }
}

fn is_test(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.starts_with("test_")
        || name.contains("_test.")
        || path.split('/').any(|d| d == "tests" || d == "test")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_only_the_drivers_import_is_theirs() {
        let dir = std::env::temp_dir().join(format!("riir-imports-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("drivers")).unwrap();
        let write = |f: &str, t: &str| std::fs::write(dir.join(f), t).unwrap();
        write(
            "drivers/main.py",
            "import a_drv, shared\nrunpy.run_path(join(here, 'b_drv.py'))\n",
        );
        write("drivers/a_drv.py", "from .deep import x\n");
        write("drivers/b_drv.py", "import far\n");
        write("drivers/deep.py", "");
        write("drivers/shared.py", "");
        write("drivers/program.py", "import shared\n");
        write("drivers/far.py", "");
        write("app.py", "from drivers import far\n");
        let known = HashSet::from([
            "drivers/main.py",
            "drivers/a_drv.py",
            "drivers/b_drv.py",
            "drivers/deep.py",
            "drivers/shared.py",
            "drivers/program.py",
            "drivers/far.py",
            "app.py",
        ]);
        let helpers = ["drivers/main.py".to_string()];
        assert_eq!(
            only_theirs(&dir, &helpers, &known),
            ["drivers/a_drv.py", "drivers/b_drv.py", "drivers/deep.py"]
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
