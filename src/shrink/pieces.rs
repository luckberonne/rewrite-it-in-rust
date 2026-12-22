//! Ways to cut an input into pieces that make sense to remove.

/// A part of an input. Like a `Range`, but it can be copied.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Span {
    pub(super) start: usize,
    pub(super) end: usize,
}

impl Span {
    pub(super) fn new(start: usize, end: usize) -> Self {
        Span { start, end }
    }

    pub(super) fn all(data: &[u8]) -> Self {
        Span::new(0, data.len())
    }

    pub(super) fn of(self, data: &[u8]) -> &[u8] {
        &data[self.start..self.end]
    }

    pub(super) fn len(self) -> usize {
        self.end - self.start
    }
}

/// Lines, each with its newline.
pub(super) fn lines(data: &[u8]) -> Vec<Span> {
    let mut start = 0;
    data.split_inclusive(|b| *b == b'\n')
        .map(|line| {
            let span = Span::new(start, start + line.len());
            start = span.end;
            span
        })
        .collect()
}

/// Characters. A byte that is not valid UTF-8 is a piece of its own.
pub(super) fn chars(data: &[u8]) -> Vec<Span> {
    let mut out = Vec::new();
    let mut at = 0;
    for chunk in data.utf8_chunks() {
        for c in chunk.valid().chars() {
            out.push(Span::new(at, at + c.len_utf8()));
            at += c.len_utf8();
        }
        for _ in chunk.invalid() {
            out.push(Span::new(at, at + 1));
            at += 1;
        }
    }
    out
}

/// Words, numbers and runs of blanks; any other character is alone.
pub(super) fn words(data: &[u8]) -> Vec<Span> {
    #[derive(PartialEq, Clone, Copy)]
    enum Kind {
        Word,
        Blank,
        Other,
    }
    let kind = |span: Span| {
        let text = std::str::from_utf8(span.of(data)).unwrap_or_default();
        match text.chars().next() {
            Some(c) if c.is_alphanumeric() || c == '_' => Kind::Word,
            Some(' ' | '\t') => Kind::Blank,
            _ => Kind::Other,
        }
    };
    let mut out: Vec<Span> = Vec::new();
    let mut last = Kind::Other;
    for span in chars(data) {
        let this = kind(span);
        match out.last_mut() {
            Some(word) if this == last && this != Kind::Other => word.end = span.end,
            _ => out.push(span),
        }
        last = this;
    }
    out
}

/// Something between brackets, between double quotes, or between an XML tag and its closing one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Group {
    /// Brackets included.
    pub(super) whole: Span,
    pub(super) inside: Span,
    pub(super) depth: usize,
}

/// The end of the string that starts at `at`, if it closes on the same line.
fn string_end(data: &[u8], at: usize) -> Option<usize> {
    let mut i = at + 1;
    while i < data.len() {
        match data[i] {
            b'"' => return Some(i + 1),
            b'\n' => return None,
            b'\\' => i += 2,
            _ => i += 1,
        }
    }
    None
}

/// The XML tag at `at`: its name, whether it closes one, whether it stands alone, and its end.
fn tag(data: &[u8], at: usize) -> Option<(&[u8], bool, bool, usize)> {
    let closes = data.get(at + 1) == Some(&b'/');
    let from = at + 1 + usize::from(closes);
    let len = data[from..]
        .iter()
        .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b':' | b'.'))
        .count();
    if !data.get(from).is_some_and(u8::is_ascii_alphabetic) {
        return None;
    }
    let name = &data[from..from + len];
    let rest = &data[from + len..];
    let end = rest.iter().position(|b| matches!(b, b'>' | b'<'))?;
    (rest[end] == b'>').then(|| {
        let alone = end > 0 && rest[end - 1] == b'/';
        (name, closes, alone, from + len + end + 1)
    })
}

/// The groups of an input, the outermost first and in order. The first one is the input itself.
/// Brackets inside a string are text; brackets that don't match are ignored.
pub(super) fn groups(data: &[u8]) -> Vec<Group> {
    /// What opened: a bracket (waiting for its other half) or a tag (for its name).
    enum Open<'a> {
        Bracket(u8),
        Tag(&'a [u8]),
    }
    // How far back a closing bracket looks for its other half, so that a pile of brackets that
    // never close doesn't take forever.
    const LOOK_BACK: usize = 64;
    let find = |open: &[(Open<'_>, usize, usize)], wanted: &dyn Fn(&Open<'_>) -> bool| {
        let from = open.len().saturating_sub(LOOK_BACK);
        open[from..]
            .iter()
            .rposition(|(o, ..)| wanted(o))
            .map(|n| from + n)
    };
    let mut out = vec![Group {
        whole: Span::all(data),
        inside: Span::all(data),
        depth: 0,
    }];
    let mut open: Vec<(Open<'_>, usize, usize)> = Vec::new();
    let mut i = 0;
    while i < data.len() {
        let mut next = i + 1;
        let mut closes = None;
        match data[i] {
            b'"' => {
                if let Some(end) = string_end(data, i) {
                    next = end;
                    out.push(Group {
                        whole: Span::new(i, end),
                        inside: Span::new(i + 1, end - 1),
                        depth: 0,
                    });
                }
            }
            b'(' => open.push((Open::Bracket(b')'), i, next)),
            b'[' => open.push((Open::Bracket(b']'), i, next)),
            b'{' => open.push((Open::Bracket(b'}'), i, next)),
            b @ (b')' | b']' | b'}') => {
                closes = find(&open, &|o| matches!(o, Open::Bracket(end) if *end == b));
            }
            b'<' => {
                if let Some((name, closing, alone, end)) = tag(data, i) {
                    next = end;
                    if closing {
                        closes = find(&open, &|o| matches!(o, Open::Tag(n) if *n == name));
                    } else if !alone {
                        open.push((Open::Tag(name), i, next));
                    }
                }
            }
            _ => {}
        }
        if let Some(depth) = closes {
            let (_, start, inside) = open[depth];
            open.truncate(depth);
            out.push(Group {
                whole: Span::new(start, next),
                inside: Span::new(inside, i),
                depth: 0,
            });
        }
        i = next;
    }
    // An unclosed bracket is no group, so the depth is counted at the end, over the real ones.
    out.sort_by_key(|g| (g.whole.start, std::cmp::Reverse(g.whole.end)));
    let mut around: Vec<usize> = Vec::new();
    for g in out.iter_mut().skip(1) {
        while around.last().is_some_and(|end| *end <= g.whole.start) {
            around.pop();
        }
        around.push(g.whole.end);
        g.depth = around.len();
    }
    out
}

/// The groups directly inside the `i`th one.
pub(super) fn children(groups: &[Group], i: usize) -> impl Iterator<Item = usize> {
    let depth = groups[i].depth;
    (i + 1..groups.len())
        .take_while(move |n| groups[*n].depth > depth)
        .filter(move |n| groups[*n].depth == depth + 1)
}

/// The items of a group and what separates them: commas if there are any at that level, else
/// semicolons, else the lines, groups and words themselves.
pub(super) fn items(data: &[u8], inside: Span) -> (Vec<Span>, &'static [u8]) {
    for (separator, glue) in [(b',', b"," as &[u8]), (b';', b";")] {
        let cuts = top_level(data, inside, separator);
        if !cuts.is_empty() {
            let starts = std::iter::once(inside.start).chain(cuts.iter().map(|c| c + 1));
            let ends = cuts.iter().copied().chain([inside.end]);
            return (
                starts.zip(ends).map(|(a, b)| Span::new(a, b)).collect(),
                glue,
            );
        }
    }
    (loose_items(data, inside), b"")
}

/// Where `separator` is in a group, outside the strings and groups inside it.
fn top_level(data: &[u8], inside: Span, separator: u8) -> Vec<usize> {
    let mut out = Vec::new();
    let mut depth = 0usize;
    let mut i = inside.start;
    while i < inside.end {
        match data[i] {
            b'"' => {
                i = string_end(data, i).unwrap_or(i + 1);
                continue;
            }
            b'(' | b'[' | b'{' => depth += 1,
            b')' | b']' | b'}' => depth = depth.saturating_sub(1),
            b if b == separator && depth == 0 => out.push(i),
            _ => {}
        }
        i += 1;
    }
    out
}

fn shifted(span: Span, by: usize) -> Span {
    Span::new(span.start + by, span.end + by)
}

/// Whole groups (the ones directly inside) and the words between them.
fn loose_items(data: &[u8], inside: Span) -> Vec<Span> {
    let part = inside.of(data);
    let mut out = Vec::new();
    let mut at = 0;
    let text = |out: &mut Vec<Span>, from: usize, to: usize| {
        out.extend(
            words(&part[from..to])
                .into_iter()
                .map(|w| shifted(w, inside.start + from)),
        );
    };
    for g in groups(part).iter().filter(|g| g.depth == 1) {
        text(&mut out, at, g.whole.start);
        out.push(shifted(g.whole, inside.start));
        at = g.whole.end;
    }
    text(&mut out, at, part.len());
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cut<'a>(data: &'a str, pieces: &[Span]) -> Vec<&'a str> {
        pieces.iter().map(|p| &data[p.start..p.end]).collect()
    }

    #[test]
    fn pieces_cover_the_input() {
        let samples: [&[u8]; 6] = [
            b"",
            b"a\n\nb",
            b"one\r\ntwo\r\n",
            "añb e\u{301} 日本 x_1\t \t!?".as_bytes(),
            b"\xff\xc3 a\x80\n",
            b"no newline",
        ];
        for data in samples {
            for split in [lines, chars, words] {
                let mut at = 0;
                for p in split(data) {
                    assert!(p.start == at && p.end > p.start, "{data:?}: {p:?}");
                    at = p.end;
                }
                assert_eq!(at, data.len(), "{data:?}");
            }
        }
        let text = "x_1  + 日本";
        assert_eq!(
            cut(text, &words(text.as_bytes())),
            ["x_1", "  ", "+", " ", "日本"]
        );
    }

    #[test]
    fn finds_nested_groups_in_order() {
        let shown = |data: &str| -> Vec<(usize, String)> {
            groups(data.as_bytes())
                .iter()
                .map(|g| (g.depth, data[g.inside.start..g.inside.end].to_string()))
                .collect()
        };
        let own = |v: &[(usize, &str)]| -> Vec<(usize, String)> {
            v.iter().map(|(d, s)| (*d, (*s).to_string())).collect()
        };
        assert_eq!(
            shown("f([1],{2})"),
            own(&[(0, "f([1],{2})"), (1, "[1],{2}"), (2, "1"), (2, "2")])
        );
        // Strings hide brackets; a quote that never closes on its line is just a character.
        assert_eq!(
            shown(r#"["]\"["]"#),
            own(&[(0, r#"["]\"["]"#), (1, r#""]\"[""#), (2, r#"]\"["#)])
        );
        assert_eq!(shown("[\" ]"), own(&[(0, "[\" ]"), (1, "\" ")]));
        // Brackets that don't match.
        assert_eq!(shown(")(a]{b}"), own(&[(0, ")(a]{b}"), (1, "b")]));
        assert_eq!(
            shown("<a x='1'><b>t</b><br/>1 < 2</a>"),
            own(&[
                (0, "<a x='1'><b>t</b><br/>1 < 2</a>"),
                (1, "<b>t</b><br/>1 < 2"),
                (2, "t")
            ])
        );
    }

    #[test]
    fn items_ignore_separators_of_inner_groups() {
        let of = |data: &str| {
            let (pieces, glue) = items(data.as_bytes(), Span::all(data.as_bytes()));
            let pieces: Vec<String> = cut(data, &pieces).iter().map(|s| s.to_string()).collect();
            (pieces, glue)
        };
        let (pieces, glue) = of(r#""a,b": [1,2], "c": 3"#);
        assert_eq!((pieces.len(), glue), (2, &b","[..]), "{pieces:?}");
        let (pieces, _) = of("a(1;2); b");
        assert_eq!(pieces, ["a(1;2)", " b"]);
        let (pieces, glue) = of("(f x) y");
        assert_eq!(
            (pieces, glue),
            (vec!["(f x)".into(), " ".into(), "y".into()], &b""[..])
        );
    }

    #[test]
    fn deep_nesting_is_not_recursion() {
        let deep = "[".repeat(100_000) + &"]".repeat(100_000);
        assert_eq!(groups(deep.as_bytes()).len(), 100_001);
    }
}
