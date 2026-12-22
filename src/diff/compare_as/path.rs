//! Paths into a JSON value, such as `$.items[*].id`: a small part of JSONPath, without filters.

use super::json::{Kind, Reading};
use anyhow::{Result, bail};
use std::fmt::Write as _;

/// Characters shown of a path: one into very deep nesting can be megabytes long.
const MAX_SHOWN: usize = 120;

#[derive(Debug, Clone, PartialEq, Eq)]
enum Step {
    /// `.name` or `["name"]`
    Key(String),
    /// `[2]`
    Index(usize),
    /// `[*]` or `.*`
    Any,
    /// `..`: any number of levels, before the step that comes next.
    Deep,
}

#[derive(Debug, Clone)]
pub struct JsonPath {
    text: String,
    steps: Vec<Step>,
}

impl JsonPath {
    pub fn new(text: &str) -> Result<Self> {
        let Some(rest) = text.strip_prefix('$') else {
            bail!("path `{text}` has to start with `$`, the whole document: `$.items[*].id`");
        };
        let mut steps = Vec::new();
        let mut rest = rest;
        while !rest.is_empty() {
            if let Some(after) = rest.strip_prefix("..") {
                steps.push(Step::Deep);
                rest = after;
                if !rest.starts_with('[') {
                    rest = name(text, rest, &mut steps)?;
                }
            } else if let Some(after) = rest.strip_prefix('.') {
                rest = name(text, after, &mut steps)?;
            } else if let Some(after) = rest.strip_prefix('[') {
                rest = bracket(text, after, &mut steps)?;
            } else {
                bail!("path `{text}`: expected `.` or `[` before `{rest}`");
            }
        }
        Ok(JsonPath {
            text: text.to_string(),
            steps,
        })
    }

    pub fn as_str(&self) -> &str {
        &self.text
    }

    /// The positions in the path to go on from inside a value, given the ones that led to it.
    fn advance(&self, at: usize, key: Option<&[u8]>, index: usize, mut go: impl FnMut(usize)) {
        let deep = self.steps.get(at) == Some(&Step::Deep);
        if deep {
            go(at);
        }
        let at = at + usize::from(deep);
        let fits = match self.steps.get(at) {
            Some(Step::Key(name)) => key == Some(name.as_bytes()),
            Some(Step::Index(i)) => key.is_none() && *i == index,
            Some(Step::Any) => true,
            Some(Step::Deep) | None => false,
        };
        if fits {
            go(at + 1);
        }
    }
}

/// A name after a dot: up to the next step.
fn name<'a>(path: &str, rest: &'a str, steps: &mut Vec<Step>) -> Result<&'a str> {
    let end = rest.find(['.', '[']).unwrap_or(rest.len());
    let (name, rest) = rest.split_at(end);
    match name {
        "" => bail!("path `{path}`: a name is missing after a dot"),
        "*" => steps.push(Step::Any),
        name if name.contains(['"', '\'', ']']) => {
            bail!("path `{path}`: write a key with symbols as `[\"{name}\"]`")
        }
        name => steps.push(Step::Key(name.to_string())),
    }
    Ok(rest)
}

/// What goes between brackets: an index, `*` or a key in quotes.
fn bracket<'a>(path: &str, rest: &'a str, steps: &mut Vec<Step>) -> Result<&'a str> {
    let quote = rest.chars().next().filter(|c| matches!(c, '"' | '\''));
    if let Some(quote) = quote {
        let mut key = String::new();
        let mut chars = rest.char_indices().skip(1);
        while let Some((i, c)) = chars.next() {
            match c {
                '\\' => key.extend(chars.next().map(|(_, c)| c)),
                c if c == quote => {
                    let Some(after) = rest[i + 1..].strip_prefix(']') else {
                        break;
                    };
                    steps.push(Step::Key(key));
                    return Ok(after);
                }
                c => key.push(c),
            }
        }
        bail!("path `{path}`: a key in brackets ends with {quote}]");
    }
    let Some((inside, after)) = rest.split_once(']') else {
        bail!("path `{path}`: a `[` is not closed");
    };
    steps.push(match inside {
        "*" => Step::Any,
        digits => match digits.parse() {
            Ok(index) if digits.bytes().all(|b| b.is_ascii_digit()) => Step::Index(index),
            _ => bail!(
                "path `{path}`: `[{inside}]` is not supported: use `[*]`, an index from 0, or a key in quotes"
            ),
        },
    });
    Ok(after)
}

/// The value inside which the search is, and the paths that may end there.
struct Level {
    end: u32,
    /// Which path, and the position in it.
    paths: Vec<(usize, usize)>,
    index: usize,
}

/// Call `found` with each value that a path leads to, and the number of the path. It says whether
/// to look inside that value.
pub(super) fn find(
    reading: &Reading,
    root: u32,
    paths: &[&JsonPath],
    mut found: impl FnMut(u32, usize) -> bool,
) {
    let end = reading.node(root).next;
    let mut levels: Vec<Level> = Vec::new();
    let mut i = root;
    while i < end {
        while levels.last().is_some_and(|l| i >= l.end) {
            levels.pop();
        }
        let mut here: Vec<(usize, usize)> = Vec::new();
        match levels.last_mut() {
            None => here.extend((0..paths.len()).map(|p| (p, 0))),
            Some(parent) => {
                let key = reading.key(i);
                let in_list = reading.raw_key(i).is_empty();
                for (p, at) in &parent.paths {
                    let key = (!in_list).then_some(&*key);
                    paths[*p].advance(*at, key, parent.index, |at| {
                        if !here.contains(&(*p, at)) {
                            here.push((*p, at));
                        }
                    });
                }
                parent.index += 1;
            }
        }
        let mut inside = true;
        for (p, at) in &here {
            if *at == paths[*p].steps.len() {
                inside &= found(i, *p);
            }
        }
        let node = reading.node(i);
        let holds = matches!(node.kind, Kind::List | Kind::Object);
        if !inside || here.is_empty() || !holds {
            i = node.next;
            continue;
        }
        levels.push(Level {
            end: node.next,
            paths: here,
            index: 0,
        });
        i += 1;
    }
}

/// `$.items[2].name`: how to get to a value from the root of its document.
pub(super) fn show(reading: &Reading, target: u32) -> String {
    let roots = reading.items.iter().filter_map(|item| match item {
        super::json::Item::Json(root) => Some(*root),
        super::json::Item::Text(..) => None,
    });
    let mut at = roots.take_while(|r| *r <= target).last().unwrap_or(target);
    let mut steps = Vec::new();
    while at != target {
        let inside = reading
            .children(at)
            .enumerate()
            .take_while(|(_, c)| *c <= target)
            .last();
        let Some((index, child)) = inside else {
            break;
        };
        steps.push(if reading.raw_key(child).is_empty() {
            format!("[{index}]")
        } else {
            step(&String::from_utf8_lossy(&reading.key(child)))
        });
        at = child;
    }
    let mut path = String::from("$");
    let long = steps.iter().map(String::len).sum::<usize>() > MAX_SHOWN;
    let (head, tail) = if long && steps.len() > 8 {
        (&steps[..4], &steps[steps.len() - 4..])
    } else {
        (&steps[..], &[][..])
    };
    path.push_str(&head.concat());
    if !tail.is_empty() {
        let _ = write!(path, "…{}", tail.concat());
    }
    path
}

fn step(key: &str) -> String {
    let plain = !key.is_empty()
        && key
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, '_' | '-'));
    if plain {
        return format!(".{key}");
    }
    let mut step = String::from("[\"");
    for c in key.chars() {
        match c {
            '"' | '\\' => step.extend(['\\', c]),
            c if c.is_control() => step.extend(c.escape_default()),
            c => step.push(c),
        }
    }
    step + "\"]"
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(path: &str, json: &str) -> Vec<String> {
        let reading = Reading::of(json.as_bytes().to_vec());
        let mut all = Vec::new();
        find(&reading, 0, &[&JsonPath::new(path).unwrap()], |i, _| {
            all.push(show(&reading, i));
            true
        });
        all
    }

    #[test]
    fn finds_what_a_path_leads_to() {
        let json = r#"{"id":1,"items":[{"id":2,"a.b":{"id":3}},{"id":4,"0":5}],"é":{}}"#;
        assert_eq!(found("$", json), ["$"]);
        assert_eq!(found("$.id", json), ["$.id"]);
        assert_eq!(
            found("$.items[*].id", json),
            ["$.items[0].id", "$.items[1].id"]
        );
        assert_eq!(found("$.items[1]", json), ["$.items[1]"]);
        // A key is not an index.
        assert!(found("$.items[*][0]", json).is_empty());
        assert_eq!(found(r#"$.items[*]["0"]"#, json), ["$.items[1].0"]);
        assert_eq!(found("$.*", json), ["$.id", "$.items", "$.é"]);
        assert_eq!(found("$[\"é\"]", json), ["$.é"]);
        assert_eq!(
            found("$.items[*]['a.b'].id", json),
            [r#"$.items[0]["a.b"].id"#]
        );
        assert_eq!(
            found("$..id", json),
            [
                "$.id",
                "$.items[0].id",
                r#"$.items[0]["a.b"].id"#,
                "$.items[1].id"
            ]
        );
        assert_eq!(found("$..[1]", json), ["$.items[1]"]);
        assert!(found("$.itmes[*].id", json).is_empty());
        assert_eq!(found("$.a", r#"{"\u0061":1}"#), ["$.a"]);
    }

    #[test]
    fn a_path_that_says_nothing_is_an_error() {
        for wrong in [
            "",
            "items",
            ".items",
            "/items/0",
            "$items",
            "$.",
            "$..",
            "$.a..",
            "$.a[",
            "$.a[]",
            "$.a[-1]",
            "$.a[+1]",
            "$.a[1:2]",
            "$.a[?(@.b)]",
            "$[\"a]",
            "$['a'",
            "$.a]",
        ] {
            assert!(JsonPath::new(wrong).is_err(), "{wrong}");
        }
    }

    #[test]
    fn a_path_into_deep_nesting_stays_short() {
        let depth = 100_000;
        let json = r#"{"a":"#.repeat(depth) + "1" + &"}".repeat(depth);
        let reading = Reading::of(json.into_bytes());
        let last = u32::try_from(reading.nodes.len() - 1).unwrap();
        assert_eq!(show(&reading, last), "$.a.a.a.a….a.a.a.a");
        let deep = JsonPath::new("$..a..a..a").unwrap();
        let mut count = 0;
        find(&reading, 0, &[&deep], |_, _| {
            count += 1;
            true
        });
        assert_eq!(count, depth - 2);
    }
}
