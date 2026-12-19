//! The port the crate map recommends: npm `semver` -> crate `semver`.
use semver::{Version, VersionReq};
use std::fs;

fn main() {
    let path = std::env::args().nth(1).expect("input file");
    let text = fs::read_to_string(path).expect("read");
    let mut out = Vec::new();
    for line in text.lines().filter(|l| !l.is_empty()) {
        let mut it = line.split('\t');
        let op = it.next().unwrap_or("");
        let a = it.next().unwrap_or("");
        let b = it.next();
        let r = match op {
            "valid" => Version::parse(a).map(|v| v.to_string()).unwrap_or_else(|_| "null".into()),
            "cmp" => match (Version::parse(a), Version::parse(b.unwrap_or(""))) {
                (Ok(x), Ok(y)) => (x.cmp(&y) as i32).to_string(),
                _ => "error".into(),
            },
            "sat" => match (Version::parse(a), VersionReq::parse(b.unwrap_or(""))) {
                (Ok(v), Ok(r)) => r.matches(&v).to_string(),
                _ => "false".into(),
            },
            "range" => VersionReq::parse(a).map(|r| r.to_string()).unwrap_or_else(|_| "null".into()),
            _ => "unknown-op".into(),
        };
        let q = |s: &str| serde_json_like(s);
        out.push(format!("{op}\t{}\t{}\t=> {r}", q(a), b.map(q).unwrap_or_else(|| "null".into())));
    }
    println!("{}", out.join("\n"));
}

/// JSON string quoting, enough for the characters in the corpus.
fn serde_json_like(s: &str) -> String {
    let mut o = String::from("\"");
    for c in s.chars() {
        match c {
            '"' => o.push_str("\\\""),
            '\\' => o.push_str("\\\\"),
            '\n' => o.push_str("\\n"),
            c if (c as u32) < 0x20 => o.push_str(&format!("\\u{:04x}", c as u32)),
            c => o.push(c),
        }
    }
    o.push('"');
    o
}
