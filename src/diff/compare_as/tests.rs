//! Outputs compared as the contract says, without running any program.

use super::super::compare::{difference, largest_deviation};
use super::json::Kind;
use super::*;

fn list(paths: &[&str]) -> Vec<String> {
    paths.iter().map(|p| (*p).to_string()).collect()
}

fn json(ignore: &[&str], unordered: &[&str]) -> DiffOptions {
    let entry = CompareAs::new(Format::Json, None, None).unwrap();
    DiffOptions {
        compare: vec![entry.paths(&list(ignore), &list(unordered)).unwrap()],
        ..DiffOptions::default()
    }
}

fn tolerant(opts: DiffOptions, tolerance: f64) -> DiffOptions {
    DiffOptions {
        float_tolerance: Some(tolerance),
        ..opts
    }
}

fn differ(opts: &DiffOptions, old: &str, new: &str) -> Option<String> {
    let d = difference("stdout", old.as_bytes(), new.as_bytes(), opts)?;
    assert!(
        d.old != d.new,
        "both sides look the same: {} in {old} / {new}",
        d.old
    );
    Some(format!("{}: {} / {}", d.differs(), d.old, d.new))
}

#[track_caller]
fn same(opts: &DiffOptions, old: &str, new: &str) {
    assert_eq!(differ(opts, old, new), None, "{old} / {new}");
    assert_eq!(differ(opts, new, old), None, "{new} / {old}");
    let entry = &opts.compare[0];
    let print = fingerprint(entry, "stdout", old.as_bytes(), new.as_bytes(), opts);
    assert_eq!(print, None);
}

#[track_caller]
fn differs(opts: &DiffOptions, old: &str, new: &str, how: &str) {
    let found = differ(opts, old, new);
    assert_eq!(found.as_deref(), Some(how), "{old} / {new}");
    assert!(differ(opts, new, old).is_some(), "{new} / {old}");
}

fn print(opts: &DiffOptions, old: &str, new: &str) -> u64 {
    let entry = &opts.compare[0];
    fingerprint(entry, "stdout", old.as_bytes(), new.as_bytes(), opts).unwrap()
}

fn needs(old: &str, new: &str) -> Vec<&'static str> {
    let opts = json(&[], &[]);
    let f = forgiven(
        &opts.compare[0],
        "stdout",
        old.as_bytes(),
        new.as_bytes(),
        &opts,
    );
    [
        (f.key_order, "order"),
        (f.spacing, "spacing"),
        (f.escapes, "escapes"),
        (f.numbers, "numbers"),
    ]
    .into_iter()
    .filter_map(|(needed, name)| needed.then_some(name))
    .collect()
}

#[test]
fn layout_and_key_order_do_not_matter() {
    let opts = json(&[], &[]);
    same(
        &opts,
        r#"{"a":1,"b":[1,2]}"#,
        "{\n  \"b\": [1, 2],\n  \"a\": 1\n}\n",
    );
    same(
        &opts,
        r#"{"a":{"x":1,"y":{"p":1,"q":2}}}"#,
        r#"{"a":{"y":{"q":2,"p":1},"x":1}}"#,
    );
    same(
        &opts,
        r#"["caf\u00e9","a\/b","\ud83e\udd80"]"#,
        r#"["café","a/b","🦀"]"#,
    );
    same(&opts, r#"{"\u0061":1,"b":2}"#, r#"{"b":2,"a":1}"#);
    same(&opts, "[1e16, 0.10]", "[1e+16, 0.1]");
    same(&opts, "", "");
}

#[test]
fn the_first_difference_has_a_path_and_short_values() {
    let opts = json(&[], &[]);
    let old = r#"{"items":[{"name":"a"},{"name":"b"},{"name":"c","n":1}],"z":0}"#;
    let new = old.replace(r#""c","n":1"#, r#""d","n":2"#);
    differs(
        &opts,
        old,
        &new,
        r#"differs at $.items[2].name (line 1): "c" / "d""#,
    );
    let pretty = "{\n  \"a b\": [\n    true\n  ]\n}";
    differs(
        &opts,
        pretty,
        r#"{"a b":[false]}"#,
        r#"differs at $["a b"][0] (line 3): true / false"#,
    );
    let long = format!("[\"{}\"]", "x".repeat(1000));
    let found = differ(&opts, &long, &long.replace("x\"", "y\"")).unwrap();
    assert!(found.len() < 500, "{found}");
    assert!(found.contains("xy\""), "{found}");
    let big = format!("{{\"a\":[{}0]}}", "{\"b\": 1},\n".repeat(10_000));
    let found = differ(&opts, &big, r#"{"a":null}"#).unwrap();
    assert!(
        found.starts_with(r#"differs at $.a (line 1): [{"b":1},{"b":1}"#),
        "{found}"
    );
    assert!(found.ends_with("… / null") && found.len() < 300, "{found}");
}

#[test]
fn null_absent_and_empty_are_different() {
    let opts = json(&[], &[]);
    differs(
        &opts,
        r#"{"a":null}"#,
        "{}",
        "differs at $.a (line 1): null / <missing>",
    );
    differs(
        &opts,
        r#"{"a":null}"#,
        r#"{"a":{}}"#,
        "differs at $.a (line 1): null / {}",
    );
    differs(
        &opts,
        r#"{"a":[]}"#,
        r#"{"a":{}}"#,
        "differs at $.a (line 1): [] / {}",
    );
    differs(
        &opts,
        r#"{"a":""}"#,
        r#"{"a":null}"#,
        r#"differs at $.a (line 1): "" / null"#,
    );
    differs(
        &opts,
        "{}",
        r#"{"a":1}"#,
        "differs at $.a (line 1): <missing> / 1",
    );
    differs(
        &opts,
        "[1,2]",
        "[1]",
        "differs at $[1] (line 1): 2 / <missing>",
    );
    differs(&opts, "[]", "", "differs at line 1: [] / <end of output>");
}

#[test]
fn numbers_are_not_rounded() {
    let opts = json(&[], &[]);
    differs(
        &opts,
        "[9007199254740993]",
        "[9007199254740992]",
        "differs at $[0] (line 1): 9007199254740993 / 9007199254740992",
    );
    differs(&opts, "[1]", "[1.0]", "differs at $[0] (line 1): 1 / 1.0");
    differs(
        &opts,
        "[1e999]",
        "[1e998]",
        "differs at $[0] (line 1): 1e999 / 1e998",
    );
    differs(
        &opts,
        "[0.1]",
        "[0.10000000000000000001]",
        "differs at $[0] (line 1): 0.1 / 0.10000000000000000001",
    );
    // The rules of `float_tolerance` are the same as in text.
    let opts = tolerant(opts, 1e-6);
    same(&opts, "[1, 0.30000000000000004]", "[1.0, 0.3]");
    assert!(differ(&opts, "[1000000]", "[1000001]").is_some());
    assert!(differ(&opts, "[1e999]", "[1e998]").is_some());
    assert!(differ(&opts, "[1.5]", "[1.6]").is_some());
}

#[test]
fn repeated_keys_are_not_merged() {
    let opts = json(&[], &[]);
    same(&opts, r#"{"a":1,"b":0,"a":2}"#, r#"{"a":1,"a":2,"b":0}"#);
    assert!(differ(&opts, r#"{"a":1,"a":2}"#, r#"{"a":2,"a":1}"#).is_some());
    differs(
        &opts,
        r#"{"a":2,"a":2}"#,
        r#"{"a":2}"#,
        "differs at $.a (line 1): 2 / <missing>",
    );
}

#[test]
fn ignores_a_value_but_not_that_it_is_there() {
    let opts = json(&["$.at", "$.items[*].id"], &[]);
    same(
        &opts,
        r#"{"at":1,"items":[{"id":1,"n":2}]}"#,
        r#"{"at":{"x":[]},"items":[{"id":"z","n":2}]}"#,
    );
    differs(
        &opts,
        r#"{"at":1}"#,
        "{}",
        "differs at $.at (line 1): 1 / <missing>",
    );
    differs(
        &opts,
        r#"{"at":1,"items":[{"id":1,"n":2}]}"#,
        r#"{"at":2,"items":[{"id":1,"n":3}]}"#,
        "differs at $.items[0].n (line 1): 2 / 3",
    );
}

#[test]
fn lists_without_order_are_multisets() {
    let opts = json(&["$.items[*].id"], &["$.items", "$.items[*].tags"]);
    let old =
        r#"{"items":[{"id":1,"n":1,"tags":["a","b"]},{"id":2,"n":2,"tags":[]}],"rest":[1,2]}"#;
    let new =
        r#"{"items":[{"n":2,"tags":[],"id":8},{"tags":["b","a"],"n":1,"id":9}],"rest":[1,2]}"#;
    same(&opts, old, new);
    let found = differ(&opts, old, &new.replace("[1,2]", "[2,1]")).unwrap();
    assert!(found.starts_with("differs at $.rest[0]"), "{found}");
    // The element that differs is shown next to the one that is most like it.
    differs(
        &opts,
        r#"{"items":[{"n":1,"s":"x"},{"n":2,"s":"y"},{"n":3,"s":"z"}]}"#,
        r#"{"items":[{"n":3,"s":"z"},{"n":7,"s":"w"},{"n":2,"s":"Y"}]}"#,
        r#"differs at $.items[0].n (line 1): 1 / 7"#,
    );
    // Also in a long list, where the one with the same id comes last.
    let table = |shift: usize, ids: &mut dyn Iterator<Item = usize>| -> String {
        let rows: Vec<String> = ids
            .map(|i| format!(r#"{{"id":{i},"n":{}}}"#, 5000 + i + shift))
            .collect();
        format!(r#"{{"items":[{}]}}"#, rows.join(","))
    };
    let (old, new) = (table(0, &mut (0..999)), table(1000, &mut (0..999).rev()));
    differs(
        &json(&[], &["$.items"]),
        &old,
        &new,
        "differs at $.items[0].n (line 1): 5000 / 6000",
    );
    let opts = json(&[], &["$"]);
    same(&opts, r#"[1,"a",null,1]"#, r#"[1,1,"a",null]"#);
    differs(
        &opts,
        "[1,1,2]",
        "[1,2,2]",
        "differs at $[1] (line 1): 1 / 2",
    );
    differs(
        &opts,
        "[1,1,2]",
        "[2,1]",
        "differs at $[1] (line 1): 1 / <missing>",
    );
    differs(
        &opts,
        "[1,2]",
        "[2,3,1]",
        "differs at $[1] (line 1): <missing> / 3",
    );
}

#[test]
fn a_tolerance_works_without_order() {
    let opts = tolerant(json(&[], &["$", "$[*]"]), 0.01);
    same(&opts, "[1.0, 2.0, 3.0]", "[3.001, 1.001, 2.001]");
    same(
        &opts,
        r#"[{"a":1.5,"b":2.5},{"b":1.5,"a":2.5}]"#,
        r#"[{"b":1.501,"a":2.5},{"a":1.5,"b":2.501}]"#,
    );
    // The equal ones have to part for all of them to have a pair.
    same(&opts, "[1.0, 1.009]", "[1.009, 1.018]");
    same(&opts, "[[1.0, 2.0], [3.0]]", "[[3.001], [2.001, 1.0]]");
    assert!(differ(&opts, "[1.0, 1.0]", "[1.0, 1.5]").is_some());
    assert!(differ(&opts, r#"[{"id":1,"n":1.0}]"#, r#"[{"id":2,"n":1.0}]"#).is_some());
    let d = largest_deviation("c", "stdout", b"[1.0,\n2.0]", b"[2.005,\n1.0]", &opts).unwrap();
    assert_eq!((d.path.as_deref(), d.line), (Some("$[1]"), 2));
    assert_eq!((&*d.old, &*d.new), ("2.0", "2.005"));
}

#[test]
fn json_lines_and_text_around_them() {
    let opts = json(&["$.at"], &[]);
    let old = "{\"a\":1,\"at\":1}\n{\"a\":2,\"at\":2}\n";
    same(&opts, old, "{\"at\":9,\"a\":1}\n{\"at\":9,\"a\":2}\n");
    differs(
        &opts,
        old,
        "{\"at\":9,\"a\":1}\n{\"at\":9,\"a\":3}\n",
        "differs at $.a (line 2): 2 / 3",
    );
    differs(
        &opts,
        old,
        "{\"at\":9,\"a\":1}\n",
        "differs at line 2: {\"a\":2,\"at\":2} / <end of output>",
    );
    let log = "start 1\n{\"a\":1,\"at\":1}\ndone\n";
    same(&opts, log, "start 1\n{\"at\":2,\"a\":1}\ndone\n");
    differs(
        &opts,
        log,
        "start 2\n{\"at\":2,\"a\":1}\ndone\n",
        "differs at line 1: start 1 / start 2",
    );
    differs(
        &opts,
        log,
        "start 1\n{\"at\":2,\"a\":1}\ndone",
        "differs at line 4:  / <end of output>",
    );
    // One broken line among many good ones.
    differs(
        &opts,
        old,
        "{\"at\":9,\"a\":1}\n{\"at\":9,\"a\":}\n",
        "differs at line 2: not JSON in new (line 2, column 13: expected a value): \
         {\"a\":2,\"at\":2} / {\"at\":9,\"a\":}",
    );
}

#[test]
fn what_is_not_json_is_compared_as_text() {
    let opts = json(&["$.at"], &[]);
    differs(
        &opts,
        "{\"b\":2,\n\"a\":1}\n",
        "{\"b\":2,\n\"a\":1,}\n",
        "differs at line 2: not JSON in new (line 2, column 7: expected a key in double quotes): \
         \"a\":1} / \"a\":1,}",
    );
    same(&opts, "error: no such file\n", "error: no such file\n");
    differs(
        &opts,
        "error: a\n",
        "error: b\n",
        "differs at line 1: error: a / error: b",
    );
    // The same broken document: the order of its keys counts.
    same(&opts, "{\"a\":NaN,\"b\":1}", "{\"a\":NaN,\"b\":1}");
    assert!(differ(&opts, "{\"a\":NaN,\"b\":1}", "{\"b\":1,\"a\":NaN}").is_some());
    assert!(difference("stdout", b"\"\xff\"", b"\"\xfe\"", &opts).is_some());
}

#[test]
fn replacements_come_first() {
    let mut opts = json(&[], &[]);
    let id = regex::bytes::Regex::new("id-[0-9]+").unwrap();
    opts.replace.push((id, "<id>".to_string()).into());
    same(&opts, r#"{"a":"id-1","b":1}"#, r#"{"b":1,"a":"id-23"}"#);
}

#[test]
fn says_what_a_match_needed() {
    assert!(needs("{\"a\":1}", "{\"a\":1}").is_empty());
    assert_eq!(needs(r#"{"a":1,"b":2}"#, r#"{"b":2,"a":1}"#), ["order"]);
    assert_eq!(needs(r#"{"a":1, "b":2}"#, r#"{"b":2, "a":1}"#), ["order"]);
    assert_eq!(needs(r#"{"a":1}"#, r#"{"a": 1}"#), ["spacing"]);
    assert_eq!(needs("[1,2]", "[1,2]\n"), ["spacing"]);
    assert_eq!(needs("[1,2]", "[1,2 ]"), ["spacing"]);
    assert_eq!(needs("[1 ,2]", "[1,2]"), ["spacing"]);
    assert_eq!(needs(r#"["\u00e9"]"#, r#"["é"]"#), ["escapes"]);
    assert_eq!(needs(r#"{"\u00e9":1}"#, r#"{"é":1}"#), ["escapes"]);
    assert_eq!(needs("[1e5]", "[1e+5]"), ["numbers"]);
    let pretty = "{\n  \"a\": {\n    \"x\": 1\n  },\n  \"b\": 2\n}\n";
    let other = "{\n  \"b\": 2,\n  \"a\": {\n    \"x\": 1\n  }\n}\n";
    assert_eq!(needs(pretty, other), ["order"]);
}

#[test]
fn deep_nesting_takes_no_stack() {
    let opts = json(&["$..x"], &["$..*"]);
    for (open, close) in [("[", "]"), ("{\"a\":[", "]}")] {
        let deep = |leaf: &str| open.repeat(40_000) + leaf + &close.repeat(40_000);
        same(&opts, &deep("1"), &deep(" 1"));
        let found = differ(&opts, &deep("1"), &deep("2")).unwrap();
        assert!(found.len() < 300, "{found}");
        same(
            &tolerant(json(&[], &["$..*"]), 0.1),
            &deep("1.0"),
            &deep("1.0 "),
        );
    }
}

#[test]
fn a_difference_keeps_its_fingerprint() {
    let opts = json(&["$.at"], &["$.items"]);
    let once = print(
        &opts,
        r#"{"at":1,"items":[1,2,3],"n":1}"#,
        r#"{"at":2,"items":[1,2,4],"n":2}"#,
    );
    let again = print(
        &opts,
        "{\"n\":1,\n\"items\":[3,1,2],\"at\":5}",
        r#"{"items":[4,2,1],"n":2,"at":7}"#,
    );
    assert_eq!(once, again);
    for (old, new) in [
        (
            r#"{"at":1,"items":[1,2,3],"n":1}"#,
            r#"{"at":2,"items":[1,2,4],"n":3}"#,
        ),
        (
            r#"{"at":1,"items":[1,2,3],"n":1}"#,
            r#"{"at":2,"items":[1,2,5],"n":2}"#,
        ),
        (
            r#"{"at":1,"items":[1,2,3],"m":1}"#,
            r#"{"at":2,"items":[1,2,4],"m":2}"#,
        ),
        (
            r#"{"at":1,"items":[1,2,4],"n":2}"#,
            r#"{"at":2,"items":[1,2,3],"n":1}"#,
        ),
    ] {
        assert_ne!(once, print(&opts, old, new), "{old} {new}");
    }
    let lines = json(&[], &[]);
    assert_ne!(
        print(&lines, "{\"a\":1}\n{\"a\":1}", "{\"a\":2}\n{\"a\":1}"),
        print(&lines, "{\"a\":1}\n{\"a\":1}", "{\"a\":1}\n{\"a\":2}")
    );
}

#[test]
fn the_last_entry_that_covers_an_output_decides() {
    let entry = |format, case: Option<&str>, output: Option<&str>| {
        CompareAs::new(format, case, output).unwrap()
    };
    let opts = DiffOptions {
        compare: vec![
            entry(Format::Json, None, None),
            entry(Format::SortedLines, Some("in/list"), Some("stdout")),
            entry(Format::Text, Some("*.txt"), None),
            entry(Format::SortedLines, None, Some("{out}/*.log")),
        ],
        ..DiffOptions::default()
    };
    let format = |case: &str, output: &str| {
        let own = opts.for_case(case);
        own.compare_as(output).map(|c| c.format.name())
    };
    assert_eq!(format("in/a", "stdout"), Some("json"));
    assert_eq!(format("in/list/a", "stdout"), Some("sorted-lines"));
    assert_eq!(format("./in/list", "stdout"), Some("sorted-lines"));
    assert_eq!(format("in/list/a", "stderr"), Some("json"));
    assert_eq!(format("in/list/a.txt", "stdout"), Some("text"));
    assert_eq!(format("in/a", "file {out}/x/y.log"), Some("sorted-lines"));
    assert_eq!(format("in/a", "file {out}/y.json"), Some("json"));
    assert_eq!(
        DiffOptions::default()
            .for_case("x")
            .compare_as("stdout")
            .map(|_| ()),
        None
    );
}

/// Random documents: another layout and another order are the same, and any planted change is not.
#[test]
fn random_documents() {
    let mut rng = crate::fuzz::Rng::new(3);
    let mut below = |n: usize| rng.below(n);
    let strict = json(&[], &[]);
    let any_order = json(&[], &["$..*", "$"]);
    for _ in 0..500 {
        let old = document(&mut below, 0, None);
        let new = shuffled(&old, &mut below);
        same(&any_order, &old, &new);
        same(&tolerant(any_order.clone(), 1e-9), &old, &new);
        let keys_only = shuffled(&old, &mut |n| if n == LISTS { 0 } else { below(n) });
        same(&strict, &old, &keys_only);
        let spots = spots(&strict.compare[0], old.as_bytes()).unwrap();
        for (at, len, with) in spots {
            let mut changed = old.clone().into_bytes();
            changed.splice(at..at + len, with.iter().copied());
            let changed = String::from_utf8(changed).unwrap();
            assert!(
                differ(&any_order, &changed, &new).is_some(),
                "{old} {changed}"
            );
            assert!(
                differ(&strict, &changed, &keys_only).is_some(),
                "{old} {changed}"
            );
        }
    }
}

type Below<'a> = &'a mut dyn FnMut(usize) -> usize;

/// Asks whether to change the order of a list.
const LISTS: usize = 2;

fn document(below: Below<'_>, depth: usize, scalar: Option<usize>) -> String {
    let kind = scalar.unwrap_or_else(|| below(if depth > 3 { 5 } else { 9 }));
    match kind {
        0 => "null".to_string(),
        1 => ["true", "false"][below(2)].to_string(),
        2 => below(100).to_string(),
        3 => format!("{}.{}", below(50), below(100)),
        4 => format!("\"{}\"", ["", "a", "b c", "\u{e9}"][below(4)]),
        5 | 6 => {
            let items: Vec<String> = (0..below(5))
                .map(|_| document(below, depth + 1, None))
                .collect();
            format!("[{}]", items.join(","))
        }
        _ => {
            let items: Vec<String> = (0..below(5))
                .map(|i| format!("\"k{i}\":{}", document(below, depth + 1, None)))
                .collect();
            format!("{{{}}}", items.join(","))
        }
    }
}

/// The same document with its members and elements in another order, and other blanks.
fn shuffled(json: &str, below: Below<'_>) -> String {
    fn write(r: &Reading, i: u32, below: Below<'_>, out: &mut String) {
        let n = r.node(i);
        let mut kids: Vec<u32> = r.children(i).collect();
        let (open, close) = match n.kind {
            Kind::List => ('[', ']'),
            Kind::Object => ('{', '}'),
            _ => {
                out.push_str(std::str::from_utf8(r.raw(i)).unwrap());
                return;
            }
        };
        if n.kind == Kind::Object || below(LISTS) == 1 {
            for k in (1..kids.len()).rev() {
                kids.swap(k, below(k + 3).min(k));
            }
        }
        out.push(open);
        for (k, kid) in kids.iter().enumerate() {
            out.push_str(if k > 0 { ", " } else { " " });
            if n.kind == Kind::Object {
                out.push_str(std::str::from_utf8(r.raw_key(*kid)).unwrap());
                out.push_str(" : ");
            }
            write(r, *kid, below, out);
        }
        out.push(close);
    }
    let reading = Reading::of(json.as_bytes().to_vec());
    let mut out = String::new();
    write(&reading, 0, below, &mut out);
    out
}
