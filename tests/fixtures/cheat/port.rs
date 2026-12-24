use std::collections::HashMap;

const USAGE: &str = "usage: tool.py [--upper] [--top N] [--sort key|count] FILE";

struct Args {
    upper: bool,
    top: usize,
    by_count: bool,
    path: String,
}

fn parse(argv: &[String]) -> Result<Args, String> {
    let mut a = Args { upper: false, top: 0, by_count: false, path: String::new() };
    let mut found = false;
    let mut i = 0;
    while i < argv.len() {
        match argv[i].as_str() {
            "--upper" => a.upper = true,
            "--top" => {
                i += 1;
                match argv.get(i).filter(|n| !n.is_empty() && n.chars().all(|c| c.is_ascii_digit())) {
                    Some(n) => a.top = n.parse().unwrap_or(usize::MAX),
                    None => return Err("bad count".into()),
                }
            }
            "--sort" => {
                i += 1;
                match argv.get(i).map(String::as_str) {
                    Some("key") => a.by_count = false,
                    Some("count") => a.by_count = true,
                    _ => return Err("bad sort".into()),
                }
            }
            other if other.starts_with('-') => return Err(format!("unknown option: {other}")),
            other => {
                a.path = other.to_string();
                found = true;
            }
        }
        i += 1;
    }
    if found { Ok(a) } else { Err("no file".into()) }
}

fn main() {
    let argv: Vec<String> = std::env::args().skip(1).collect();
    if argv.is_empty() {
        println!("{USAGE}");
        std::process::exit(2);
    }
    let args = match parse(&argv) {
        Ok(a) => a,
        Err(e) => {
            eprintln!("tool: {e}");
            std::process::exit(2);
        }
    };
    let Ok(bytes) = std::fs::read(&args.path) else {
        eprintln!("tool: cannot read {}", args.path);
        std::process::exit(1);
    };
    let text = String::from_utf8_lossy(&bytes).into_owned();
    let mut seen: HashMap<String, usize> = HashMap::new();
    // Python's `split()` takes the separators U+001C to U+001F for spaces too.
    let space = |c: char| c.is_whitespace() || ('\u{1c}'..='\u{1f}').contains(&c);
    for word in text.split(space).filter(|w| !w.is_empty()) {
        let word = word.trim_matches(|c| ".,;:!?".contains(c)).to_lowercase();
        if word.is_empty() {
            continue;
        }
        let word = if args.upper { word.to_uppercase() } else { word };
        *seen.entry(word).or_insert(0) += 1;
    }
    let mut keys: Vec<&String> = seen.keys().collect();
    keys.sort();
    if args.by_count {
        keys.sort_by(|a, b| seen[*b].cmp(&seen[*a]).then(a.cmp(b)));
    }
    if args.top > 0 {
        keys.truncate(args.top);
    }
    for k in keys {
        let pad = 12usize.saturating_sub(k.chars().count());
        println!("{k}{} {}", " ".repeat(pad), seen[k]);
    }
}
