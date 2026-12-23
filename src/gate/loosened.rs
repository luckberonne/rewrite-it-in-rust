//! Is an assertion that changed as strict as the one it replaced? Only what can be shown is
//! called stricter; a rewrite that cannot be compared is reported as changed.

use regex::Regex;
use std::sync::LazyLock;

/// How an assertion that is no longer there was replaced.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum Change {
    Stricter,
    /// Looser, and how.
    Loosened(&'static str),
    /// Different, and nothing says it checks as much.
    Rewritten,
}

static NUMBER: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\d+(?:\.\d+)?(?:[eE][-+]?\d+)?").expect("a fixed pattern"));

/// The macro name and the text between its outer delimiters.
fn split(a: &str) -> Option<(&str, &str)> {
    let (name, rest) = a.split_once('!')?;
    let inner = rest.get(1..rest.len().checked_sub(1)?)?;
    Some((name, inner))
}

/// The arguments at the top level, without the message: `a,b,"why"` of an `assert_eq!` is `a` and `b`.
fn args(inner: &str) -> Vec<String> {
    let (mut out, mut depth, mut quoted, mut start) = (Vec::new(), 0usize, false, 0);
    let mut escaped = false;
    for (i, c) in inner.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '(' | '[' | '{' if !quoted => depth += 1,
            ')' | ']' | '}' if !quoted => depth = depth.saturating_sub(1),
            ',' if !quoted && depth == 0 => {
                out.push(inner[start..i].to_string());
                start = i + 1;
            }
            _ => {}
        }
    }
    out.push(inner[start..].to_string());
    out
}

/// `assert_eq!(a,b)` and `assert!(a==b)` say the same: one form for both.
pub(super) fn canonical(a: &str) -> String {
    let Some((name, inner)) = split(a) else {
        return a.to_string();
    };
    let list = args(inner);
    let base = name
        .trim_start_matches("debug_")
        .trim_start_matches("prop_");
    match (base, list.as_slice()) {
        ("assert_eq", [x, y, ..]) => format!("eq:{x}|{y}"),
        ("assert", [c, ..]) => match c.split_once("==") {
            Some((x, y)) if !y.contains("==") && !x.contains(['<', '>', '!']) => {
                format!("eq:{x}|{y}")
            }
            _ => format!("true:{c}"),
        },
        _ => a.to_string(),
    }
}

/// Always true, whatever the code does.
pub(super) fn is_trivial(a: &str) -> bool {
    let c = canonical(a);
    if let Some(rest) = c.strip_prefix("eq:")
        && let Some((x, y)) = rest.split_once('|')
    {
        return x == y;
    }
    matches!(c.as_str(), "true:true" | "true:!false" | "true:1==1")
}

fn weak_check(inner: &str) -> bool {
    [
        ".is_ok()",
        ".is_some()",
        ".is_err()",
        ".is_none()",
        ".is_empty()",
        ".len()>0",
        ".contains(",
    ]
    .iter()
    .any(|w| inner.contains(w))
}

fn numbers(text: &str) -> Vec<f64> {
    NUMBER
        .find_iter(text)
        .filter_map(|m| m.as_str().parse().ok())
        .collect()
}

fn shape(text: &str) -> String {
    NUMBER.replace_all(text, "#").to_string()
}

/// A number in the same place became larger or smaller: which way is looser depends on the
/// comparison next to it.
fn compare_numbers(was: &str, now: &str) -> Option<Change> {
    if shape(was) != shape(now) {
        return None;
    }
    let (a, b) = (numbers(was), numbers(now));
    let at = a.iter().zip(&b).position(|(x, y)| x != y)?;
    let m = NUMBER.find_iter(was).nth(at)?;
    let before = &was[..m.start()];
    let up = b[at] > a[at];
    let less = before.rfind(['<', '>']).map(|i| &before[i..i + 1]);
    match (less, up) {
        (Some("<"), true) | (Some(">"), false) => {
            Some(Change::Loosened("a wider limit or tolerance"))
        }
        (Some("<"), false) | (Some(">"), true) => Some(Change::Stricter),
        _ => None,
    }
}

/// What `now` is, next to `was`.
pub(super) fn compare(was: &str, now: &str) -> Change {
    if is_trivial(now) && !is_trivial(was) {
        return Change::Loosened("it is always true");
    }
    if let Some(change) = compare_numbers(was, now) {
        return change;
    }
    let (cw, cn) = (canonical(was), canonical(now));
    let both_eq = cw.starts_with("eq:") && cn.starts_with("eq:");
    if cw.starts_with("eq:") && !both_eq {
        let inner = split(now).map_or("", |(_, i)| i);
        if weak_check(inner) || cn.starts_with("true:") {
            return Change::Loosened("an equality became a weaker check");
        }
    }
    if !cw.starts_with("eq:")
        && cn.starts_with("eq:")
        && weak_check(split(was).map_or("", |(_, i)| i))
    {
        return Change::Stricter;
    }
    if let (Some(w), Some(n)) = (cw.strip_prefix("true:"), cn.strip_prefix("true:")) {
        if n.contains(w) && n.contains("&&") {
            return Change::Stricter;
        }
        if n.contains(w) && n.contains("||") {
            return Change::Loosened("an `||` that lets it pass");
        }
    }
    Change::Rewritten
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_two_ways_to_write_an_equality_are_one() {
        assert_eq!(
            canonical("assert_eq!(f(1),2)"),
            canonical("assert!(f(1)==2)")
        );
        assert_ne!(
            canonical("assert_eq!(f(1),2)"),
            canonical("assert_eq!(f(1),3)")
        );
    }

    #[test]
    fn what_is_always_true_is_trivial() {
        for t in [
            "assert!(true)",
            "assert_eq!(1,1)",
            "assert!(1==1)",
            "assert_eq!(x.y(),x.y())",
        ] {
            assert!(is_trivial(t), "{t}");
        }
        assert!(!is_trivial("assert_eq!(f(),2)"));
    }

    #[test]
    fn looser_and_stricter_are_told_apart() {
        use Change::*;
        assert_eq!(
            compare("assert_eq!(f(),2)", "assert!(f().is_ok())"),
            Loosened("an equality became a weaker check")
        );
        assert_eq!(
            compare("assert_eq!(f(),2)", "assert!(true)"),
            Loosened("it is always true")
        );
        assert_eq!(
            compare("assert!((a-b).abs()<1e-9)", "assert!((a-b).abs()<1e-3)"),
            Loosened("a wider limit or tolerance")
        );
        assert_eq!(
            compare("assert!((a-b).abs()<1e-3)", "assert!((a-b).abs()<1e-9)"),
            Stricter
        );
        assert_eq!(
            compare("assert!(n>3)", "assert!(n>1)"),
            Loosened("a wider limit or tolerance")
        );
        assert_eq!(
            compare("assert!(r.is_ok())", "assert_eq!(r,Ok(2))"),
            Stricter
        );
        assert_eq!(compare("assert!(a)", "assert!(a&&b)"), Stricter);
        assert_eq!(
            compare("assert!(a)", "assert!(a||b)"),
            Loosened("an `||` that lets it pass")
        );
        assert_eq!(compare("assert_eq!(f(),2)", "assert_eq!(f(),3)"), Rewritten);
    }
}
