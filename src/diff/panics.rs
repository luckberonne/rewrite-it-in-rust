//! What the message of a Rust panic says about the bug.

/// Words of the message that are kept. ``called `Option::unwrap()` on a `None` value`` has six, and
/// what follows tends to be about the input.
const WORDS: usize = 6;

/// Where the program panicked: `src/main.rs:7:52`. `None` if `stderr` has no panic.
pub(super) fn place(stderr: &str) -> Option<&str> {
    let (_, rest) = stderr.split_once("panicked at ")?;
    let line = rest.lines().next().unwrap_or("");
    // Before Rust 1.73: `panicked at 'message', src/main.rs:5:10`.
    let place = line.rsplit_once("', ").map_or(line, |(_, place)| place);
    Some(place.trim_end_matches(':'))
}

/// The file and the start of the message: ``panic in src/main.rs: index out of bounds``. Unlike
/// [`place`], it stays the same when the port gets a line more somewhere above, and on a machine that
/// keeps its sources somewhere else.
pub(super) fn lasting(stderr: &str) -> Option<String> {
    let file = file(place(stderr)?);
    let (_, rest) = stderr.split_once("panicked at ")?;
    let mut lines = rest.lines();
    let first = lines.next().unwrap_or("");
    let message = match first.strip_prefix('\'') {
        Some(old_style) => old_style
            .rsplit_once("', ")
            .map_or("", |(message, _)| message),
        None => lines.next().unwrap_or(""),
    };
    let words: Vec<&str> = message
        .split_whitespace()
        .filter(|w| !w.contains(['/', '\\']))
        .take_while(|w| !starts_value(w))
        .take(WORDS)
        .collect();
    let words = words.join(" ");
    Some(match words.trim_end_matches([':', ',']) {
        "" => format!("panic in {file}"),
        words => format!("panic in {file}: {words}"),
    })
}

/// From this word on, the message repeats something of the input.
fn starts_value(word: &str) -> bool {
    let code = word.starts_with('`');
    word.contains(|c: char| c.is_ascii_digit() || matches!(c, '"' | '\''))
        || !code && word.contains(['{', '[', '(', '<'])
}

/// The source file of a place, without what depends on the machine that built the program. The
/// compiler gives the files of a workspace from its root, and the ones of its dependencies in full.
fn file(place: &str) -> String {
    let path = place.replace('\\', "/");
    let mut path = path.as_str();
    for _ in 0..2 {
        path = path
            .rsplit_once(':')
            .filter(|(_, n)| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
            .map_or(path, |(path, _)| path);
    }
    let absolute = path.starts_with('/') || path.get(1..3) == Some(":/");
    if !absolute {
        return path.to_string();
    }
    // `…/registry/src/index.crates.io-…/regex-1.11.1/src/lib.rs`, `/rustc/…/library/core/src/…`
    let named = path.contains("/registry/src/") || path.contains("/library/");
    let parts: Vec<&str> = path.split('/').collect();
    let src = parts.iter().rposition(|p| *p == "src");
    let from = src.map_or(parts.len() - 1, |i| i - usize::from(named && i > 0));
    parts[from..].join("/")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(place: &str, message: &str) -> Option<String> {
        lasting(&format!(
            "warning: x\nthread 'main' (12) panicked at {place}:\n{message}\nnote: run with"
        ))
    }

    #[test]
    fn an_edit_elsewhere_or_another_machine_changes_nothing() {
        let unwrap = "called `Option::unwrap()` on a `None` value";
        let want = Some(format!("panic in src/main.rs: {unwrap}"));
        for place in ["src/main.rs:7:52", "src/main.rs:812:9", r"src\main.rs:7:52"] {
            assert_eq!(at(place, unwrap), want, "{place}");
        }
        let dependency = "panic in regex-1.11.1/src/lib.rs: not implemented";
        for place in [
            "/home/ana/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/regex-1.11.1/src/lib.rs:3:1",
            r"C:\Users\ana\.cargo\registry\src\index.crates.io-6f17d22bba15001f\regex-1.11.1\src\lib.rs:3:1",
        ] {
            assert_eq!(at(place, "not implemented").as_deref(), Some(dependency));
        }
        assert_eq!(
            file("/rustc/4d91de4e48198da2/library/core/src/option.rs:1:2"),
            "core/src/option.rs"
        );
        assert_eq!(file("/work/port/util/src/a/b.rs:1:2"), "src/a/b.rs");
        assert_eq!(file("/work/build.rs:1:2"), "build.rs");
        assert_eq!(file(""), "");
    }

    #[test]
    fn keeps_what_the_message_says_and_not_the_input() {
        let message = |m: &str| at("a.rs:1:1", m).unwrap();
        for (text, want) in [
            (
                "called `Result::unwrap()` on an `Err` value: ParseIntError { kind: InvalidDigit }",
                ": called `Result::unwrap()` on an `Err` value",
            ),
            (
                "index out of bounds: the len is 3 but the index is 7",
                ": index out of bounds: the len",
            ),
            ("bad number \"12x\" in line 3", ": bad number"),
            ("can't open /tmp/a.txt", ""),
            (
                "read failed: Os { code: 2, kind: NotFound }",
                ": read failed: Os",
            ),
            (
                "not yet implemented: --width",
                ": not yet implemented: --width",
            ),
            ("", ""),
        ] {
            assert_eq!(message(text), format!("panic in a.rs{want}"));
        }
        assert_eq!(
            lasting("thread 'main' panicked at 'oh no', src/main.rs:5:10\nnote: x").as_deref(),
            Some("panic in src/main.rs: oh no")
        );
        assert_eq!(lasting("error: no panic here"), None);
    }
}
