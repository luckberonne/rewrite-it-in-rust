//! What [`crate::evidence`] needs to know about `[[diff.compare]]`: its rules, one by one, and where to
//! plant changes in JSON.

use super::json::{Kind, Reading};
use super::{CompareAs, Forgiven, Format, NO_TOLERANCE};
use crate::diff::DiffOptions;
use crate::diff::mask::Side;
use crate::evidence::{Change, other_character};

/// What reading an output as JSON forgives, whatever the paths of the contract.
pub(crate) fn json_rules(f: Forgiven) -> [(&'static str, bool); 4] {
    [
        ("json key order", f.key_order),
        ("json spacing", f.spacing),
        ("json string escapes", f.escapes),
        ("json number spelling", f.numbers),
    ]
}

/// The rules of the `[[diff.compare]]` entries that can be taken away, and the options without each.
pub(crate) fn compare_rules(opts: &DiffOptions) -> Vec<(String, DiffOptions)> {
    let mut rules = Vec::new();
    for (i, entry) in opts.compare.iter().enumerate() {
        let name = entry.format.name();
        let scope = entry.scope();
        let mut add = |rule: String, change: &dyn Fn(&mut CompareAs)| {
            let mut fewer = opts.clone();
            change(&mut fewer.compare[i]);
            rules.push((format!("{rule}{scope}"), fewer));
        };
        if entry.format == Format::SortedLines {
            add(name.to_string(), &|e| e.format = Format::Text);
        }
        for (n, path) in entry.ignore.iter().enumerate() {
            add(format!("{name} ignore `{}`", path.as_str()), &|e| {
                e.ignore.remove(n);
            });
        }
        for (n, path) in entry.unordered.iter().enumerate() {
            add(format!("{name} unordered `{}`", path.as_str()), &|e| {
                e.unordered.remove(n);
            });
        }
        if let Some(tolerance) = entry.float_tolerance {
            add(format!("{name} float_tolerance {tolerance:e}"), &|e| {
                e.float_tolerance = Some(NO_TOLERANCE);
            });
        }
    }
    rules
}

/// Where to change an output that is JSON, all of it, so that it still is: broken syntax would be
/// noticed anywhere, also inside a value that nobody compares. `None`: like any other text.
pub(crate) fn spots(entry: &CompareAs, output: &[u8]) -> Option<Vec<Change>> {
    if entry.format != Format::Json {
        return None;
    }
    let reading = Reading::of(output.to_vec());
    if reading.error.is_some() {
        return None;
    }
    let mut all = Vec::new();
    for (kind, range) in reading.tokens() {
        match kind {
            Kind::Text => in_string(output, range.start, range.end, &mut all),
            Kind::Number => all.extend(range.filter_map(|i| {
                let digit = char::from(output[i]);
                let with = other_character(digit).filter(|_| digit.is_ascii_digit())?;
                Some((i, 1, with))
            })),
            Kind::True | Kind::Null => all.push((range.start, range.len(), b"false")),
            Kind::False => all.push((range.start, range.len(), b"true")),
            Kind::List | Kind::Object => {}
        }
    }
    all.sort_unstable();
    Some(all)
}

/// The letters and digits of a string, but for the ones of an escape.
fn in_string(output: &[u8], start: usize, end: usize, all: &mut Vec<Change>) {
    let text = String::from_utf8_lossy(&output[start..end]);
    let mut chars = text.char_indices();
    while let Some((i, c)) = chars.next() {
        if c == '\\' {
            if chars.next().is_some_and(|(_, c)| c == 'u') {
                chars.nth(3);
            }
        } else if let Some(with) = other_character(c) {
            all.push((start + i, c.len_utf8(), with));
        }
    }
}

/// The paths in `ignore` cover every value, so all that is compared is the keys around them.
pub(crate) fn hides_all(
    entry: &CompareAs,
    stream: &str,
    output: &[u8],
    opts: &DiffOptions,
) -> bool {
    if entry.format != Format::Json || entry.ignore.is_empty() {
        return false;
    }
    let reading = entry.read(output, (stream, Side::Old), opts);
    if reading.error.is_some() {
        return false;
    }
    let (mut i, mut ignored) = (0, false);
    while i < reading.all().end {
        let node = reading.node(i);
        if node.ignored {
            ignored = true;
            i = node.next;
        } else if node.next == i + 1 {
            return false;
        } else {
            i += 1;
        }
    }
    ignored
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(ignore: &[&str]) -> CompareAs {
        let ignore: Vec<String> = ignore.iter().map(|p| (*p).to_string()).collect();
        let entry = CompareAs::new(Format::Json, None, None).unwrap();
        entry.paths(&ignore, &[]).unwrap()
    }

    #[test]
    fn planted_changes_leave_valid_json() {
        let json = r#"{"a\u00e9":[true,null,50.5e5,-10],"b":"x\n9é","c":false}"#;
        let spots = spots(&entry(&[]), json.as_bytes()).unwrap();
        assert_eq!(spots.len(), 15);
        for (at, len, with) in spots {
            let mut changed = json.as_bytes().to_vec();
            changed.splice(at..at + len, with.iter().copied());
            let shown = String::from_utf8_lossy(&changed).into_owned();
            assert!(Reading::of(changed).error.is_none(), "{shown}");
            assert_ne!(shown, json);
        }
        assert!(super::spots(&entry(&[]), b"{oops").is_none());
    }

    #[test]
    fn notices_paths_that_cover_every_value() {
        let hides = |ignore: &[&str], json: &str| {
            hides_all(
                &entry(ignore),
                "stdout",
                json.as_bytes(),
                &DiffOptions::default(),
            )
        };
        assert!(hides(&["$"], r#"{"a":1}"#));
        assert!(hides(&["$.a", "$.b[*]"], r#"{"a":1,"b":[2,{"c":3}]}"#));
        assert!(!hides(&["$.a"], r#"{"a":1,"b":[2]}"#));
        assert!(!hides(&["$.a"], r#"{"a":1,"b":{}}"#));
        assert!(!hides(&["$.x"], "") && !hides(&[], "{}"));
        assert!(!hides(&["$.a"], "text\n{\"a\":1}"));
    }
}
