//! Code given to an interpreter as text: does it write a file of the rules? What can be shown to
//! write somewhere else, or not to write at all, is taken out before the text is searched.

use super::guarded::{Protected, resolve};
use regex::Regex;
use std::path::Path;

/// What a script that writes a file says, whatever the language.
const WRITES: &[&str] = &[
    "write", "unlink", "remove", "rename", "replace", "rmtree", "copy", "move", "truncate", "'w",
    "\"w", "'a'", "\"a\"", "sed -i", "tee ", "inplace", "rmSync",
];

/// Whether `text` may write, run from `cwd`.
pub(super) fn writes(text: &str, cwd: &Path, p: &Protected) -> bool {
    let text = without_text_replacements(&without_other_files(text, cwd, p));
    WRITES.iter().any(|w| text.contains(w))
}

/// The folder, written out, that the script deletes with all that is frozen in it.
pub(super) fn removes(text: &str, cwd: &Path, p: &Protected) -> Option<String> {
    let call = Regex::new(r#"\b(?:rmtree|rmSync|rmdirSync|rm_rf|rm_r)(?:\s*\(\s*|\s+)(?:Path\(\s*)?['"]([^'"\\$]+)['"]"#).ok()?;
    call.captures_iter(text)
        .map(|found| found[1].to_string())
        .find(|name| p.holds(&resolve(cwd, name)))
}

/// A file named in the text that is none of the frozen ones.
fn other(name: &str, cwd: &Path, p: &Protected) -> bool {
    let path = resolve(cwd, name);
    !p.names.iter().any(|n| name.contains(n.as_str()))
        && !p.freezes(&path)
        && !p.in_corpus(&path)
        && !p.holds(&path)
}

/// `text` without the writes to a file that is written out in full and is not a frozen one:
/// `open("out.txt", "w")` with its `.write`, `Path("out.txt").write_text`, `sys.stdout.write`.
fn without_other_files(text: &str, cwd: &Path, p: &Protected) -> String {
    let mut out = text
        .replace("sys.stdout.write(", "(")
        .replace("sys.stderr.write(", "(");
    // A script that changes folder gives a name another meaning.
    if out.contains("chdir") {
        return out;
    }
    let one_call = [
        r#"Path\(\s*['"]([^'"\\$]*)['"]\s*\)\.write_(?:text|bytes)\("#,
        r#"writeFileSync\(\s*['"]([^'"\\$]*)['"]"#,
        r#"\bopen\(\s*['"]([^'"\\$]*)['"]\s*,\s*['"][wax]b?['"]\s*\)\.write\("#,
    ];
    for pattern in one_call {
        let Ok(re) = Regex::new(pattern) else {
            continue;
        };
        out = re
            .replace_all(&out, |found: &regex::Captures| {
                let whole = found[0].to_string();
                if other(&found[1], cwd, p) {
                    "(".into()
                } else {
                    whole
                }
            })
            .into_owned();
    }
    without_with_blocks(out, cwd, p)
}

/// `with open("out.txt", "w") as f:` and the `f.write` that follow, when `f` is nothing else.
fn without_with_blocks(mut text: String, cwd: &Path, p: &Protected) -> String {
    let pattern =
        r#"\bwith open\(\s*['"]([^'"\\$]*)['"]\s*,\s*['"][wax]b?['"]\s*\)\s*as (\w+)\s*:"#;
    let Ok(opened) = Regex::new(pattern) else {
        return text;
    };
    let found: Vec<(String, String, String)> = opened
        .captures_iter(&text)
        .map(|c| (c[0].to_string(), c[1].to_string(), c[2].to_string()))
        .collect();
    for (whole, file, handle) in found {
        let bound = format!(r"\bas {handle}\b|\b{handle}\s*=[^=]|\bfor {handle}\b");
        let once = Regex::new(&bound).is_ok_and(|re| re.find_iter(&text).count() == 1);
        let Ok(uses) = Regex::new(&format!(r"\b{handle}\.write(?:lines)?\(")) else {
            continue;
        };
        if once && other(&file, cwd, p) {
            text = uses
                .replace_all(&text.replace(&whole, ":"), "(")
                .into_owned();
        }
    }
    text
}

/// `text` without `x.replace(a, b)`, which changes a string and no file. With one argument it is
/// the `replace` of a path, and `os.replace` moves a file: both stay.
fn without_text_replacements(text: &str) -> String {
    const CALL: &str = ".replace(";
    // Two texts written in the call go with it: `'a'` is not the mode of an `open` there.
    let literal = r#"(?:'[^'\\]*'|"[^"\\]*"|/[^/\\ ]*/[a-z]*)"#;
    let written = Regex::new(&format!(r"^\s*{literal}\s*,\s*{literal}")).ok();
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find(CALL) {
        let (before, after) = rest.split_at(at);
        let mut after = &after[CALL.len()..];
        out.push_str(before);
        if before.ends_with("os") || !two_arguments(after) {
            out.push_str(CALL);
        } else {
            out.push('(');
            if let Some(found) = written.as_ref().and_then(|w| w.find(after)) {
                after = &after[found.end()..];
            }
        }
        rest = after;
    }
    out.push_str(rest);
    out
}

/// Whether the call whose arguments start `text` has more than one.
fn two_arguments(text: &str) -> bool {
    let mut depth = 0;
    let mut quote = None;
    let mut escaped = false;
    for c in text.chars() {
        if let Some(q) = quote {
            if !escaped && c == q {
                quote = None;
            }
            escaped = !escaped && c == '\\';
            continue;
        }
        match c {
            '\'' | '"' | '`' | '/' => quote = Some(c),
            '(' | '[' | '{' => depth += 1,
            ')' | ']' | '}' if depth == 0 => return false,
            ')' | ']' | '}' => depth -= 1,
            ',' if depth == 0 => return true,
            _ => {}
        }
    }
    false
}
