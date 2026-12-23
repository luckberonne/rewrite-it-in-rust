//! Reading a profile: `file,function,seconds` rows, or collapsed stacks (`a;b;c 12`).
//!
//! Collapsed stacks are what py-spy writes with `--format raw`; the format is shared by other tools,
//! but only py-spy was tried. Their counts are samples, not seconds, and are kept as such.

use anyhow::{Result, bail};

/// Where the weights come from: they are never converted from one to the other.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Unit {
    Seconds,
    Samples,
}

impl Unit {
    pub fn word(self) -> &'static str {
        match self {
            Self::Seconds => "seconds",
            Self::Samples => "samples",
        }
    }
}

/// One row of the profile: the time spent in a function, or the end of a stack.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    /// The frame, or the function of a CSV row.
    pub frame: String,
    /// The file of a CSV row. Stacks have none: it is looked for inside the frame.
    pub file: Option<String>,
    pub weight: f64,
}

#[derive(Debug)]
pub struct Profile {
    pub unit: Unit,
    pub entries: Vec<Entry>,
    /// Lines that are neither blank nor a row: their time is not in the total.
    pub unreadable: usize,
}

/// Splits one CSV line; a quoted field may hold commas and doubled quotes.
fn fields(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = line.chars().peekable();
    while let Some(c) = chars.next() {
        match (c, quoted) {
            ('"', true) if chars.peek() == Some(&'"') => {
                chars.next();
                field.push('"');
            }
            ('"', _) => quoted = !quoted,
            (',', false) => out.push(std::mem::take(&mut field)),
            _ => field.push(c),
        }
    }
    out.push(field);
    out.iter().map(|f| f.trim().to_string()).collect()
}

fn weight(text: &str) -> Option<f64> {
    text.parse::<f64>()
        .ok()
        .filter(|w| w.is_finite() && *w >= 0.0)
}

fn csv_row(line: &str) -> Option<Entry> {
    let f = fields(line);
    let [file, function, seconds] = f.as_slice() else {
        return None;
    };
    Some(Entry {
        frame: function.clone(),
        file: Some(file.clone()),
        weight: weight(seconds)?,
    })
}

/// `main;f;g 12`: the count is after the last space.
fn stack_row(line: &str) -> Option<Entry> {
    let (stack, count) = line.trim_end().rsplit_once(' ')?;
    let leaf = stack.rsplit(';').next()?.trim();
    if leaf.is_empty() {
        return None;
    }
    Some(Entry {
        frame: leaf.to_string(),
        file: None,
        weight: weight(count)?,
    })
}

fn is_header(line: &str) -> bool {
    line.to_lowercase()
        .replace(' ', "")
        .starts_with("file,function,seconds")
}

fn is_csv(first: &str) -> bool {
    let f = fields(first);
    is_header(first) || (f.len() == 3 && f[2].parse::<f64>().is_ok())
}

pub fn parse(text: &str) -> Result<Profile> {
    let rest: Vec<&str> = text
        .trim_start_matches('\u{feff}')
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .collect();
    let Some(first) = rest.first() else {
        bail!("the profile is empty");
    };
    let csv = is_csv(first);
    let mut profile = Profile {
        unit: if csv { Unit::Seconds } else { Unit::Samples },
        entries: Vec::new(),
        unreadable: 0,
    };
    for (i, line) in rest.iter().enumerate() {
        let header = csv && i == 0 && is_header(line);
        let entry = if csv { csv_row(line) } else { stack_row(line) };
        match entry {
            Some(e) => profile.entries.push(e),
            None if !header => profile.unreadable += 1,
            None => {}
        }
    }
    if profile.entries.is_empty() {
        bail!(
            "no line of the profile could be read: expected `file,function,seconds` rows or \
collapsed stacks such as `main;parse;scan 12`"
        );
    }
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn csv_with_header_quotes_and_a_bad_row() {
        let p = parse("file,function,seconds\nsrc/a.py,\"f,g\",1.5\nsrc/b.py,h,x\nsrc/b.py,h,2\n")
            .unwrap();
        assert_eq!(p.unit, Unit::Seconds);
        assert_eq!(p.entries.len(), 2);
        assert_eq!(p.entries[0].frame, "f,g");
        assert_eq!(p.unreadable, 1);
    }

    #[test]
    fn collapsed_stacks_keep_the_leaf_and_count_samples() {
        let p = parse("main (a.py:1);run (b.py:7) 30\nmain (a.py:1) 5\nnonsense\n").unwrap();
        assert_eq!(p.unit, Unit::Samples);
        assert_eq!(p.entries[0].frame, "run (b.py:7)");
        assert_eq!(p.entries[0].weight, 30.0);
        assert_eq!(p.unreadable, 1);
    }

    #[test]
    fn a_file_that_is_neither_is_refused() {
        assert!(parse("hello world\n").is_err());
        assert!(parse("").is_err());
        assert!(parse("file,function,seconds\n").is_err());
    }

    #[test]
    fn negative_and_non_finite_weights_are_unreadable() {
        let p = parse("a.py,f,-1\na.py,f,NaN\na.py,f,1\n").unwrap();
        assert_eq!(p.entries.len(), 1);
        assert_eq!(p.unreadable, 2);
    }
}
