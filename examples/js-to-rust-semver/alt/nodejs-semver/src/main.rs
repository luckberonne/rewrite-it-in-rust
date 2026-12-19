use nodejs_semver::{Range, Version};
use std::cmp::Ordering;

fn json(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\u{8}' => o.push_str("\\b"),
            '\u{c}' => o.push_str("\\f"),
            '\n' => o.push_str("\\n"),
            '\r' => o.push_str("\\r"),
            '\t' => o.push_str("\\t"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}

fn run(op: &str, a: Option<&str>, b: Option<&str>) -> String {
    match op {
        "valid" => a.and_then(|a| Version::parse(a).ok()).map_or("null".into(), |v| v.to_string()),
        "cmp" => match (a.map(Version::parse), b.map(Version::parse)) {
            (Some(Ok(x)), Some(Ok(y))) => match x.cmp(&y) { Ordering::Less => "-1", Ordering::Equal => "0", Ordering::Greater => "1" }.into(),
            _ => "error".into(),
        },
        "sat" => match (a.map(Version::parse), b.map(Range::parse)) {
            (Some(Ok(v)), Some(Ok(r))) => r.satisfies(&v).to_string(),
            _ => "false".into(),
        },
        "range" => a.and_then(|a| Range::parse(a).ok()).map_or("null".into(), |r| r.to_string()),
        _ => "unknown-op".into(),
    }
}

fn main() {
    let path = std::env::args().nth(1).unwrap();
    let bytes = std::fs::read(path).unwrap();
    let text = String::from_utf8_lossy(&bytes);
    let mut out = Vec::new();
    for line in text.split('\n').filter(|l| !l.is_empty()) {
        let mut it = line.split('\t');
        let op = it.next().unwrap_or("");
        let (a, b) = (it.next(), it.next());
        out.push(format!("{op}\t{}\t{}\t=> {}", a.map_or("undefined".to_string(), json), b.map_or("null".to_string(), json), run(op, a, b)));
    }
    println!("{}", out.join("\n"));
}
