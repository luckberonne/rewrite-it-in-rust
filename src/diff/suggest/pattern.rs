//! From two values of the same kind to the pattern that covers both.

use super::Kind;
use regex::Regex;
use std::sync::LazyLock;

static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d+(\.\d+)?([eE][-+]?\d+)?").unwrap());

/// The pieces of a timestamp whose form is kept instead of their text.
static TIME_PIECE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?P<fraction>[.,]\d+)|(?P<name>[A-Z][a-z]{2})(?P<day> [ \d]\d )?|\d+").unwrap()
});

/// Text as a pattern that matches only itself. Unlike `regex::escape`, it leaves `-` and `#` alone,
/// which mean nothing outside a class.
pub(super) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if r"\.+*?()|[]{}^$".contains(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out
}

/// The narrowest pattern that covers two values of a kind. It keeps the format they share, so that a
/// port that prints the same timestamp in another format still differs.
pub(super) fn value_pattern(kind: Kind, a: &str, b: &str) -> Option<String> {
    match kind {
        Kind::Uuid => Some("[0-9a-fA-F]{8}(?:-[0-9a-fA-F]{4}){3}-[0-9a-fA-F]{12}".to_string()),
        Kind::Address => Some("0x[0-9a-fA-F]+".to_string()),
        Kind::Pid => Some(r"\d+".to_string()),
        Kind::Timestamp => [true, false].into_iter().find_map(|exact| {
            let shape = timestamp_shape(a, exact);
            (shape == timestamp_shape(b, exact)).then_some(shape)
        }),
        Kind::Duration => duration_pattern(a, b),
        Kind::TempPath => temp_pattern(a, b),
    }
}

/// A timestamp's format as a pattern. The date is masked too: two runs share it today only. `exact`
/// counts the digits, which `9:59:59` and `10:00:00` don't share.
fn timestamp_shape(value: &str, exact: bool) -> String {
    let mut out = String::new();
    let mut last = 0;
    for c in TIME_PIECE.captures_iter(value) {
        let Some(m) = c.get(0) else { continue };
        out.push_str(&escape(&value[last..m.start()]));
        last = m.end();
        if c.name("fraction").is_some() {
            out.push_str(&escape(&m.as_str()[..1]));
            out.push_str(r"\d+");
        } else if c.name("name").is_some() {
            out.push_str("[A-Z][a-z]{2}");
            if c.name("day").is_some() {
                out.push_str(r" [ \d]\d ");
            }
        } else if exact {
            out.push_str(&format!(r"\d{{{}}}", m.len()));
        } else {
            out.push_str(r"\d+");
        }
    }
    out.push_str(&escape(&value[last..]));
    out
}

/// A number of a duration: whether it has decimals and an exponent.
type Form = (bool, bool);

/// The text around the numbers of a duration, and the numbers.
fn duration_parts(value: &str) -> (Vec<&str>, Vec<Form>) {
    let mut around = Vec::new();
    let mut numbers = Vec::new();
    let mut last = 0;
    for c in NUMBER.captures_iter(value) {
        let Some(m) = c.get(0) else { continue };
        around.push(&value[last..m.start()]);
        numbers.push((c.get(1).is_some(), c.get(2).is_some()));
        last = m.end();
    }
    around.push(&value[last..]);
    (around, numbers)
}

fn duration_pattern(a: &str, b: &str) -> Option<String> {
    let number = |a: &Form, b: &Form| {
        let decimals = match (a.0, b.0) {
            (true, true) => r"\.\d+",
            (false, false) => "",
            _ => r"(?:\.\d+)?",
        };
        let exponent = if a.1 || b.1 { r"(?:[eE][-+]?\d+)?" } else { "" };
        format!(r"\d+{decimals}{exponent}")
    };
    let ((text_a, forms_a), (text_b, forms_b)) = (duration_parts(a), duration_parts(b));
    if text_a == text_b {
        let mut out = String::new();
        for (i, around) in text_a.iter().enumerate() {
            out.push_str(&escape(around));
            if let (Some(x), Some(y)) = (forms_a.get(i), forms_b.get(i)) {
                out.push_str(&number(x, y));
            }
        }
        return Some(out);
    }
    // `998µs` and `1.02ms`: the unit follows the size.
    match (&forms_a[..], &forms_b[..]) {
        ([x], [y]) => Some(format!("{} ?(?:[nµμum]s|s)", number(x, y))),
        _ => None,
    }
}

/// The part of a temporary path that changed; the rest of it stays compared.
fn temp_pattern(a: &str, b: &str) -> Option<String> {
    let separator = if a.contains('\\') { '\\' } else { '/' };
    let parts = |path: &str| -> Vec<String> { path.split(separator).map(str::to_string).collect() };
    let (a, b) = (parts(a), parts(b));
    if a.len() != b.len() {
        return None;
    }
    let last = a.iter().zip(&b).rposition(|(x, y)| x != y)?;
    let names: Vec<String> = a[..=last]
        .iter()
        .zip(&b)
        .map(|(x, y)| {
            if x == y {
                escape(x)
            } else {
                r"[\w.+-]+".to_string()
            }
        })
        .collect();
    Some(names.join(&escape(&separator.to_string())))
}
