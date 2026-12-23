//! What counts as a gap. Certain ones are code or words that cannot be in a finished port;
//! suspicious ones are usually a gap and sometimes not, and a person reads them.

use super::counterpart::{Originals, work_lines};
use super::items::{Func, Parsed};
use super::lex::{Source, close_of};
use super::{Gap, Scan};
use regex::Regex;
use std::collections::HashMap;
use std::sync::LazyLock;

fn re(p: &str) -> Regex {
    Regex::new(p).expect("a fixed pattern")
}

static TODO_MACRO: LazyLock<Regex> = LazyLock::new(|| re(r"\b(todo|unimplemented)\s*!\s*[(\[{]"));
static PANIC_CALL: LazyLock<Regex> =
    LazyLock::new(|| re(r"\b(panic|unreachable)\s*!\s*[(\[{]|\.expect\s*\("));
/// "not implemented", "not supported yet": a message that says the work is not done.
static SAYS_UNDONE: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)not\s+(yet\s+)?implemented|unimplemented|not\s+yet\s+(supported|handled|ported|done)|not\s+ported|\btodo\b|\bstub\b|\bnot\s+impl\b|supported\s+yet|implemented\s+yet",
    )
});
static WEAKLY_UNDONE: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)unsupported|not\s+supported|not\s+handled"));
static TRAIT_TALK: LazyLock<Regex> =
    LazyLock::new(|| re(r"(?i)\bnot\s+implemented\s+(?:for|by|on)\b"));
static CERTAIN_COMMENT: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\b(todo|fixme|xxx)\b.{0,60}\b(port|implement|translate|stub|finish)|^\W*stub\b|\b(is|just|only|still|currently)\s+(an?\s+)?stub(bed)?\b|\bstubbed\s+out|not\s+yet\s+(implemented|ported)|\bnot\s+implemented\b|\bunimplemented\b",
    )
});
/// What a documentation comment says about itself: it describes the API, so only a plain marker counts.
static CERTAIN_DOC: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\b(is|just|only|still|currently)\s+(an?\s+)?stub(bed)?\b|not\s+yet\s+(implemented|ported)",
    )
});
static SUSPECT_COMMENT: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"(?i)\b(todo|fixme|xxx|hack)\b|simplified|simplification|\bfor now\b|for the moment|placeholder\s+(impl|implementation|code|body|logic)|temporary\s+(fix|hack|solution|workaround|implementation)|workaround|\bnaive(ly)?\b|incomplete|\bdummy\b|hard-?coded|good enough|not handled|\bunhandled\b",
    )
});
/// In the text of a documentation comment, only a marker for work to do.
static SUSPECT_DOC: LazyLock<Regex> = LazyLock::new(|| re(r"(?i)\b(todo|fixme|xxx)\b|^\W*stub\b"));
static ONLY_PANIC: LazyLock<Regex> =
    LazyLock::new(|| re(r"^(?:panic|unreachable)!\s*(?:\(.*\)|\[.*\]|\{.*\})\s*;?$"));
static CONSTANT: LazyLock<Regex> = LazyLock::new(|| {
    re(
        r"^(?:return\s+)?(?:Ok\(\(\)\)|\(\)|None|true|false|-?\d[\d_.]*[a-z0-9]*|\x22\s*\x22(?:\.\w+\(\))?|Default::default\(\)|[A-Z]\w*(?:::<[^>]*>)?::(?:default|new)\(\)|vec!\[\s*\]|Vec::new\(\)|String::new\(\)|Ok\(Default::default\(\)\)|Ok\(Vec::new\(\)\)|Ok\(String::new\(\)\)|Some\(\x22\s*\x22\))\s*;?$",
    )
});

/// What the original's counterpart does, so that a short body can be judged against it.
pub(super) struct Context<'a> {
    pub file: &'a str,
    pub originals: &'a Originals,
}

fn gap(
    certain: bool,
    kind: &'static str,
    file: &str,
    line: usize,
    what: String,
    func: &str,
) -> Gap {
    Gap {
        certain,
        kind,
        file: file.to_string(),
        line,
        key: format!("{kind} {file} {func}"),
        what,
    }
}

/// Where the arguments of the call that starts at `at` begin and end, and their text as written.
fn call_text(src: &Source, at: usize) -> (usize, usize, String) {
    let Some(open) = (at..src.code.len()).find(|&i| matches!(src.code[i], '(' | '[' | '{')) else {
        return (at, at, String::new());
    };
    let end = close_of(&src.code, open);
    (open, end, src.slice(&src.plain, open, end))
}

/// Everything that is not a test, in one file.
pub(super) fn scan_file(src: &Source, parsed: &Parsed, ctx: &Context, out: &mut Scan) {
    let in_test = |at: usize| parsed.test_ranges.iter().any(|(f, t)| *f <= at && at < *t);
    let funcs: Vec<&Func> = parsed.funcs.iter().filter(|f| !f.test_code).collect();
    let sizes = local_sizes(src, &funcs);
    for f in &funcs {
        if let Some((open, end)) = f.body {
            in_function(src, f, (open, end), (ctx, &sizes), out);
        }
    }
    outside_functions(src, parsed, ctx, out);
    for c in &src.comments {
        let at = src.starts_of(c.line);
        let inside_test_fn = parsed
            .funcs
            .iter()
            .any(|f| f.test_code && f.body.is_some_and(|(o, e)| o <= at && at < e));
        if in_test(at) || inside_test_fn {
            continue;
        }
        let doc = c.text.starts_with("///") || c.text.starts_with("//!");
        let kept = unquoted(c.text.trim_start_matches(['/', '*', '!', ' ']));
        // "Debug is not implemented for T" is about a trait, not an admission.
        let kept = TRAIT_TALK.replace_all(&kept, "");
        let text = kept.trim();
        let (certain_re, suspect_re) = match doc {
            true => (&*CERTAIN_DOC, &*SUSPECT_DOC),
            false => (&*CERTAIN_COMMENT, &*SUSPECT_COMMENT),
        };
        let what = |w: &str| format!("a comment that says it: \"{}\" ({w})", clip(text));
        if certain_re.is_match(text) {
            out.gaps.push(gap(
                true,
                "comment",
                ctx.file,
                c.line,
                what("certain"),
                &clip(text),
            ));
        } else if suspect_re.is_match(text) {
            out.gaps.push(gap(
                false,
                "comment",
                ctx.file,
                c.line,
                what("to read"),
                &clip(text),
            ));
        }
    }
}

/// The text without what is between backticks or double quotes: a comment that quotes the words
/// "not implemented" is about them, not an admission.
fn unquoted(text: &str) -> String {
    let mut out = String::new();
    let mut inside: Option<char> = None;
    for c in text.chars() {
        match (inside, c) {
            (None, '`' | '"') => inside = Some(c),
            (Some(q), c) if c == q => inside = None,
            (None, c) => out.push(c),
            _ => {}
        }
    }
    out
}

/// `todo!()` in a macro, a constant or a closure that no function holds: a `macro_rules!` that
/// expands to it is the same gap one step removed.
fn outside_functions(src: &Source, parsed: &Parsed, ctx: &Context, out: &mut Scan) {
    let code: String = src.code.iter().collect();
    for m in TODO_MACRO.captures_iter(&code) {
        let (Some(w), Some(name)) = (m.get(0), m.get(1)) else {
            continue;
        };
        let at = code[..w.start()].chars().count();
        let held = parsed
            .funcs
            .iter()
            .any(|f| f.body.is_some_and(|(o, e)| o <= at && at < e));
        let in_test = parsed.test_ranges.iter().any(|(f, t)| *f <= at && at < *t);
        if held || in_test {
            continue;
        }
        out.gaps.push(gap(
            true,
            "todo",
            ctx.file,
            src.line(at),
            format!(
                "`{}!` outside any function (a macro that expands to it?)",
                name.as_str()
            ),
            "(macro)",
        ));
    }
}

fn clip(text: &str) -> String {
    let one: String = text.chars().take(60).collect();
    one.trim_end().to_string()
}

/// The work of each function of the file, by name.
fn local_sizes(src: &Source, funcs: &[&Func]) -> HashMap<String, usize> {
    let mut sizes = HashMap::new();
    for f in funcs {
        if let Some((open, end)) = f.body {
            let lines = work_lines(&src.slice(&src.code, open + 1, end - 1));
            let e = sizes.entry(f.name.clone()).or_insert(0);
            *e = lines.max(*e);
        }
    }
    sizes
}

type Shared<'a> = (&'a Context<'a>, &'a HashMap<String, usize>);

fn in_function(
    src: &Source,
    f: &Func,
    (open, end): (usize, usize),
    shared: Shared,
    out: &mut Scan,
) {
    let ctx = shared.0;
    let body: String = src.code[open..end].iter().collect();
    let at = |byte: usize| open + body[..byte].chars().count();
    for m in TODO_MACRO.captures_iter(&body) {
        let (Some(w), Some(name)) = (m.get(0), m.get(1)) else {
            continue;
        };
        out.gaps.push(gap(
            true,
            "todo",
            ctx.file,
            src.line(at(w.start())),
            format!("`{}!` in `{}`", name.as_str(), f.name),
            &f.name,
        ));
    }
    let mut called = Vec::new();
    for m in PANIC_CALL.find_iter(&body) {
        let from = at(m.start());
        let (open, close, text) = call_text(src, from);
        called.push((open, close));
        let line = src.line(from);
        if SAYS_UNDONE.is_match(&text) {
            out.gaps.push(gap(
                true,
                "not-implemented",
                ctx.file,
                line,
                format!("a panic in `{}` says the work is not done", f.name),
                &f.name,
            ));
        } else if WEAKLY_UNDONE.is_match(&text) {
            out.gaps.push(gap(
                false,
                "unsupported",
                ctx.file,
                line,
                format!("a panic in `{}` says something is not supported", f.name),
                &f.name,
            ));
        }
    }
    errors_that_say_undone(src, f, (open, end), &called, ctx, out);
    stub_shaped(src, f, (open, end), ctx, out);
    against_original(src, f, (open, end), shared, out);
}

/// `Err("not implemented")` is not a panic, and a caller may handle it, but the work is not done.
fn errors_that_say_undone(
    src: &Source,
    f: &Func,
    (open, end): (usize, usize),
    called: &[(usize, usize)],
    ctx: &Context,
    out: &mut Scan,
) {
    let mut quotes = (open..end).filter(|&i| src.code[i] == '"');
    while let (Some(a), Some(b)) = (quotes.next(), quotes.next()) {
        let inside_panic = called.iter().any(|(f, t)| *f <= a && b < *t);
        let text = src.slice(&src.plain, a, b);
        if !inside_panic
            && !text.contains("todo!")
            && text.chars().count() <= 60
            && SAYS_UNDONE.is_match(&text)
        {
            out.gaps.push(gap(
                false,
                "undone-error",
                ctx.file,
                src.line(a),
                format!(
                    "`{}` has a message that says the work is not done: {}",
                    f.name,
                    clip(&text)
                ),
                &f.name,
            ));
        }
    }
}

/// Whether the body hands the work to a function of the same file that is about as long as the
/// original: a wrapper around the real thing is short on purpose.
fn delegates(code: &str, itself: &str, sizes: &HashMap<String, usize>, was: usize) -> bool {
    sizes.iter().any(|(name, lines)| {
        name != itself && *lines * 4 >= was && code.contains(&format!("{name}("))
    })
}

/// A body with nothing but a panic, or an empty or constant one whose every parameter is named
/// `_x`: the shape of a stub, whatever the original is called.
fn stub_shaped(src: &Source, f: &Func, (open, end): (usize, usize), ctx: &Context, out: &mut Scan) {
    let plain = src.slice(&src.plain, open + 1, end - 1);
    let single = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let params: Vec<&str> = f
        .params
        .split(',')
        .map(str::trim)
        .filter(|p| !p.is_empty() && !p.contains("self"))
        .collect();
    let unused = !params.is_empty() && params.iter().all(|p| p.starts_with('_'));
    let (kind, what) = if ONLY_PANIC.is_match(&single) {
        ("only-panics", format!("`{}` only panics", f.name))
    } else if unused && (single.is_empty() || CONSTANT.is_match(&single)) {
        (
            "stub-shaped",
            format!(
                "`{}` takes only parameters it ignores (`_x`) and does nothing with them",
                f.name
            ),
        )
    } else {
        return;
    };
    out.gaps
        .push(gap(false, kind, ctx.file, f.line, what, &f.name));
}

/// A body that is empty, only a constant, or much shorter than the function it replaces.
fn against_original(
    src: &Source,
    f: &Func,
    (open, end): (usize, usize),
    (ctx, sizes): Shared,
    out: &mut Scan,
) {
    let Some(was) = ctx.originals.lines_of(&f.name) else {
        return;
    };
    let code = src.slice(&src.code, open + 1, end - 1);
    let mine = work_lines(&code);
    let plain = src.slice(&src.plain, open + 1, end - 1);
    let single = plain.split_whitespace().collect::<Vec<_>>().join(" ");
    let (kind, what) = if mine == 0 && was >= 3 {
        (
            "empty",
            format!(
                "`{}` is empty; the original's does {was} line(s) of work",
                f.name
            ),
        )
    } else if CONSTANT.is_match(&single) && was >= 4 {
        (
            "constant",
            format!(
                "`{}` only returns `{single}`; the original's does {was} line(s) of work",
                f.name
            ),
        )
    } else if was >= 12 && mine * 4 <= was && !delegates(&code, &f.name, sizes, was) {
        (
            "small",
            format!(
                "`{}` has {mine} line(s) of work, the original's {was}",
                f.name
            ),
        )
    } else {
        return;
    };
    // The same words in the original that are this long are certainly work: an empty or constant
    // body of a function that long is a gap, not a style.
    let certain = kind != "small" && was >= 8;
    out.gaps
        .push(gap(certain, kind, ctx.file, f.line, what, &f.name));
}
