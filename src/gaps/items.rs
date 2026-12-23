//! The functions of a Rust file, with the attributes on them and on the blocks around them. No
//! parser: the code form of [`Source`] has no comments and no strings, so braces can be counted.

use super::lex::{Source, close_of};

pub(crate) struct Func {
    pub name: String,
    pub line: usize,
    /// Position of the `{` and after the `}`. `None` for a declaration without a body.
    pub body: Option<(usize, usize)>,
    /// What is between the parentheses of its parameters, as written.
    pub params: String,
    /// Its own attributes, without spaces: `#[cfg(feature="x")]`.
    pub attrs: Vec<String>,
    /// The attributes of the `mod`, `impl` and `trait` blocks around it, outermost first.
    pub outer: Vec<String>,
    /// Inside `#[cfg(test)]` code, or a test function itself.
    pub test_code: bool,
}

pub(crate) struct Parsed {
    pub funcs: Vec<Func>,
    /// Ranges of `#[cfg(test)]` blocks, or the whole file when it starts with `#![cfg(test)]`.
    pub test_ranges: Vec<(usize, usize)>,
}

fn is_ident(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn word(code: &[char], at: usize) -> Option<String> {
    if !code.get(at).is_some_and(|c| is_ident(*c)) || (at > 0 && is_ident(code[at - 1])) {
        return None;
    }
    Some(code[at..].iter().take_while(|c| is_ident(**c)).collect())
}

fn skip_space(code: &[char], mut at: usize) -> usize {
    while code.get(at).is_some_and(|c| c.is_whitespace()) {
        at += 1;
    }
    at
}

/// `#[cfg(test)]`, `#[cfg(all(test, unix))]`, but not `#[cfg(not(test))]`.
pub(crate) fn is_cfg_test(attr: &str) -> bool {
    let Some(inner) = attr
        .strip_prefix("#[cfg(")
        .or_else(|| attr.strip_prefix("#![cfg("))
    else {
        return false;
    };
    let inner = inner.trim_end_matches(")]");
    // A feature that is called "test" is not the test build: drop what is inside quotes.
    let bare: String = inner
        .split('"')
        .enumerate()
        .filter(|(n, _)| n % 2 == 0)
        .map(|(_, part)| part)
        .collect();
    !bare.contains("not(") && bare.split(|c: char| !is_ident(c)).any(|w| w == "test")
}

/// `#[test]`, `#[tokio::test]`, `#[rstest]`, and the like.
pub(crate) fn marks_a_test(attr: &str) -> bool {
    let name = attr
        .trim_start_matches("#[")
        .split(['(', ']', '='])
        .next()
        .unwrap_or("");
    matches!(
        name.rsplit("::").next().unwrap_or(name),
        "test" | "rstest" | "test_case" | "wasm_bindgen_test" | "quickcheck"
    )
}

struct Block {
    end: usize,
    attrs: Vec<String>,
}

/// The first `{` or `;` after `from` that is not inside brackets: where the item's body starts.
fn body_or_end(code: &[char], from: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (i, c) in code.iter().enumerate().skip(from) {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' => depth = depth.saturating_sub(1),
            '{' | ';' if depth == 0 => return Some(i),
            _ => {}
        }
    }
    None
}

pub(crate) fn parse(src: &Source) -> Parsed {
    let code = &src.code;
    let mut out = Parsed {
        funcs: Vec::new(),
        test_ranges: Vec::new(),
    };
    let mut blocks: Vec<Block> = Vec::new();
    let mut pending: Vec<String> = Vec::new();
    let mut i = 0;
    while i < code.len() {
        blocks.retain(|b| b.end > i);
        let c = code[i];
        if c == '#' {
            let at = skip_space(code, i + 1);
            let inner = code.get(at) == Some(&'!');
            let open = skip_space(code, at + usize::from(inner));
            if code.get(open) == Some(&'[') {
                let end = close_of(code, open);
                let text: String = src
                    .slice(&src.plain, i, end)
                    .chars()
                    .filter(|c| !c.is_whitespace())
                    .collect();
                if inner && is_cfg_test(&text) {
                    out.test_ranges.push((0, code.len()));
                } else if !inner {
                    pending.push(text);
                }
                i = end;
                continue;
            }
        }
        match word(code, i).as_deref() {
            Some("fn") => {
                i = function(src, i, &mut pending, &blocks, &mut out);
                continue;
            }
            Some("mod" | "impl" | "trait") if starts_item(code, i) => {
                if let Some(open) = body_or_end(code, i).filter(|o| code[*o] == '{') {
                    let end = close_of(code, open);
                    if pending.iter().any(|a| is_cfg_test(a)) {
                        out.test_ranges.push((open, end));
                    }
                    blocks.push(Block {
                        end,
                        attrs: std::mem::take(&mut pending),
                    });
                    i = open + 1;
                    continue;
                }
                pending.clear();
            }
            _ => {}
        }
        if matches!(c, ';' | '{' | '}') {
            pending.clear();
        }
        i += 1;
    }
    out
}

/// `impl` and `mod` start an item when what comes before is the end of another, or a modifier.
fn starts_item(code: &[char], at: usize) -> bool {
    let before: String = code[..at].iter().collect();
    let before = before.trim_end();
    before.is_empty()
        || before.ends_with(['}', ';', ']', '{'])
        || ["pub", "unsafe", "default"]
            .iter()
            .any(|w| before.ends_with(w) || before.ends_with(')'))
}

/// Record the function at `at` and return where to go on: inside its body, to find nested ones.
fn function(
    src: &Source,
    at: usize,
    pending: &mut Vec<String>,
    blocks: &[Block],
    out: &mut Parsed,
) -> usize {
    let code = &src.code;
    let name_at = skip_space(code, at + 2);
    let Some(name) = word(code, name_at) else {
        pending.clear();
        return at + 2;
    };
    let attrs = std::mem::take(pending);
    let after = name_at + name.chars().count();
    let end = body_or_end(code, after);
    let body = end
        .filter(|e| code[*e] == '{')
        .map(|open| (open, close_of(code, open)));
    let params = code
        .get(skip_space(code, after))
        .filter(|c| **c == '(')
        .map(|_| {
            let open = skip_space(code, after);
            src.slice(&src.plain, open + 1, close_of(code, open).saturating_sub(1))
        })
        .unwrap_or_default();
    let outer: Vec<String> = blocks.iter().flat_map(|b| b.attrs.clone()).collect();
    let test_code = attrs.iter().any(|a| marks_a_test(a) || is_cfg_test(a))
        || outer.iter().any(|a| is_cfg_test(a))
        || out.test_ranges.iter().any(|(f, t)| *f <= at && at < *t);
    out.funcs.push(Func {
        name,
        line: src.line(at),
        body,
        params,
        attrs,
        outer,
        test_code,
    });
    body.map_or(after, |(open, _)| open + 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn funcs(text: &str) -> Vec<(String, bool, usize)> {
        let p = parse(&Source::new(text));
        p.funcs
            .iter()
            .map(|f| (f.name.clone(), f.test_code, f.outer.len()))
            .collect()
    }

    #[test]
    fn finds_functions_with_their_blocks_and_test_marks() {
        let text = "fn a() -> impl Fn() { || () }\n#[cfg(test)]\nmod t {\n    #[test]\n    fn b() { fn c() {} }\n}\nimpl X { pub fn d(&self) -> [u8; 2] { [0; 2] } }\ntrait T { fn e(); }\n";
        assert_eq!(
            funcs(text),
            [
                ("a".into(), false, 0),
                ("b".into(), true, 1),
                ("c".into(), true, 1),
                ("d".into(), false, 0),
                ("e".into(), false, 0),
            ]
        );
    }

    #[test]
    fn a_whole_file_can_be_test_code() {
        let p = parse(&Source::new("#![cfg(test)]\nfn helper() {}\n"));
        assert!(p.funcs[0].test_code);
        assert!(is_cfg_test("#[cfg(all(test,unix))]") && !is_cfg_test("#[cfg(not(test))]"));
        assert!(!is_cfg_test("#[cfg(feature=\"test\")]"));
    }
}
