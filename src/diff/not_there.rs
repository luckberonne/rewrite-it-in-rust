//! Windows: `cmd /c` ends with 1 for a command that it does not find, as many programs do for
//! errors of their own, and what it says then is in the language of the system. So the program is
//! looked for instead. Only a plain name or path is judged: in doubt, the command ran.

use std::ffi::OsStr;
use std::path::Path;

/// What cmd runs by itself, without a file.
const BUILTINS: &[&str] = &[
    "assoc", "break", "call", "cd", "chcp", "chdir", "cls", "color", "copy", "date", "del", "dir",
    "echo", "endlocal", "erase", "exit", "for", "ftype", "goto", "if", "md", "mkdir", "mklink",
    "move", "path", "pause", "popd", "prompt", "pushd", "rd", "rem", "ren", "rename", "rmdir",
    "set", "setlocal", "shift", "start", "time", "title", "type", "ver", "verify", "vol",
];

/// The program that the line starts with, when it can be looked for.
fn program(line: &str) -> Option<&str> {
    let line = line.trim_start();
    let word = match line.strip_prefix('"') {
        Some(rest) => {
            let (word, after) = rest.split_once('"')?;
            if !(after.is_empty() || after.starts_with([' ', '\t'])) {
                return None;
            }
            word
        }
        None => {
            let word = line.split([' ', '\t']).next()?;
            // `dir/b`, `echo.` and `cd\` are builtins too.
            let start = word.split(['.', '/', '\\', ':', '+', '[', ']']).next()?;
            if BUILTINS.iter().any(|b| start.eq_ignore_ascii_case(b)) {
                return None;
            }
            word
        }
    };
    let special = |c| "&|<>()^%!=,;\"*?{}@".contains(c);
    (!word.is_empty() && !word.contains(special)).then_some(word)
}

/// Whether cmd, started in `cwd`, has no file to run for `line`. `path` and `extensions` are its
/// `PATH` and `PATHEXT`.
pub(super) fn not_there(line: &str, cwd: &Path, path: Option<&OsStr>, extensions: &str) -> bool {
    let Some(word) = program(line) else {
        return false;
    };
    let mut folders = vec![cwd.to_path_buf()];
    if !word.contains(['/', '\\', ':']) {
        let listed = path.into_iter().flat_map(std::env::split_paths);
        folders.extend(listed.map(|folder| cwd.join(folder)));
    }
    !folders.iter().any(|folder| {
        let file = folder.join(word);
        file.is_file()
            || extensions.split(';').filter(|e| !e.is_empty()).any(|e| {
                let mut named = file.clone().into_os_string();
                named.push(e);
                Path::new(&named).is_file()
            })
    })
}

#[cfg(test)]
mod tests {
    use super::{not_there, program};

    #[test]
    fn only_a_plain_program_is_looked_for() {
        for (line, word) in [
            ("tool a b", Some("tool")),
            ("  ./bin/tool \"%RIIR_INPUT%\"", Some("./bin/tool")),
            (
                "\"C:\\Program Files\\t.exe\" x",
                Some("C:\\Program Files\\t.exe"),
            ),
            ("type x", None),
            ("DIR/b", None),
            ("echo.", None),
            ("cd x && tool", None),
            ("%COMSPEC% /c x", None),
            ("(tool x)", None),
            ("A=1 tool", None),
            ("\"a\"b x", None),
            ("\"unclosed x", None),
            ("", None),
        ] {
            assert_eq!(program(line), word, "{line}");
        }
    }

    #[test]
    fn a_program_is_looked_for_in_the_folder_and_then_in_the_path() {
        let dir = std::env::temp_dir().join(format!("riir-not-there-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::write(dir.join("here.cmd"), "x").unwrap();
        std::fs::write(dir.join("bin/listed.exe"), "x").unwrap();
        let path = std::env::join_paths([dir.join("bin")]).unwrap();
        let gone = |line| not_there(line, &dir, Some(&path), ".exe;.cmd");
        assert!(!gone("here x"));
        assert!(!gone("here.cmd x"));
        assert!(!gone("listed x"));
        assert!(!gone("bin/listed x"));
        assert!(gone("nowhere x"));
        // A path is not looked for in `PATH`.
        assert!(gone("./listed x"));
        assert!(not_there("listed", &dir, None, ".exe"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
