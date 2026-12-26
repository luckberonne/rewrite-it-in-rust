//! `lcov.info`, which the coverage tools of most languages can write.

use super::{FileCover, Function};
use anyhow::{Result, bail};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

pub(super) fn read(text: &str, dir: &Path) -> Result<BTreeMap<PathBuf, FileCover>> {
    let mut found: BTreeMap<PathBuf, FileCover> = BTreeMap::new();
    let mut at: Option<PathBuf> = None;
    for line in text.lines() {
        let line = line.trim();
        if line == "end_of_record" {
            at = None;
            continue;
        }
        let Some((key, rest)) = line.split_once(':') else {
            continue;
        };
        if key == "SF" {
            let path = dir.join(rest);
            let path = path.canonicalize().unwrap_or(path);
            found.entry(path.clone()).or_default().loaded = true;
            at = Some(path);
            continue;
        }
        let Some(file) = at.as_ref().and_then(|p| found.get_mut(p)) else {
            continue;
        };
        let parts: Vec<&str> = rest.split(',').collect();
        match (key, parts.as_slice()) {
            ("DA", [line, count, ..]) => {
                let Ok(number) = line.parse() else {
                    bail!("a line of the lcov file could not be read: {key}:{rest}");
                };
                // Lines start at 1, and some tools use 0 for what is in none.
                if number == 0 {
                    continue;
                }
                file.lines.insert(number);
                // Some tools write a count as `1e3` or `-1`.
                if count.parse::<f64>().is_ok_and(|n| n > 0.0) {
                    file.ran.insert(number);
                }
            }
            ("FN", [line, more @ ..]) if !more.is_empty() => {
                let Ok(first) = line.parse::<u32>() else {
                    continue;
                };
                // Newer versions say where it ends, and a name can have commas.
                let end = more[0].parse::<u32>().ok().filter(|_| more.len() > 1);
                let name = more[usize::from(end.is_some())..].join(",");
                let lines = end.map_or(Vec::new(), |end| (first..=end).collect());
                let new = Function { lines, ran: false };
                file.functions.entry((first, name, 0)).or_insert(new);
            }
            ("FNDA", [count, name @ ..]) => {
                let name = name.join(",");
                if count.parse::<f64>().is_ok_and(|n| n > 0.0) {
                    let same = file
                        .functions
                        .iter_mut()
                        .filter(|((_, n, _), _)| *n == name);
                    same.for_each(|(_, f)| f.ran = true);
                }
            }
            _ => {}
        }
    }
    if found.values().all(|f| f.lines.is_empty()) {
        bail!("no line of code in it (`SF:` and `DA:` lines): is it an lcov file?");
    }
    for file in found.values_mut() {
        end_functions(file);
    }
    Ok(found)
}

/// Where a function ends, when the file does not say: before the next one.
fn end_functions(file: &mut FileCover) {
    let starts: Vec<u32> = file.functions.keys().map(|(line, _, _)| *line).collect();
    for ((line, _, _), f) in &mut file.functions {
        let end = match f.lines.last() {
            Some(last) => *last,
            None => starts
                .iter()
                .find(|s| *s > line)
                .map_or(u32::MAX, |next| next - 1),
        };
        f.lines = file.lines.range(*line..=end.max(*line)).copied().collect();
    }
}

#[cfg(test)]
mod tests {
    use super::read;
    use std::path::Path;

    #[test]
    fn records_of_the_same_file_add_up() {
        let text = "TN:a\nSF:/x/a.c\nFN:1,main\nFN:5,9,f(int, int)\nFNDA:1,main\nFNDA:0,f(int, int)\nDA:1,1\nDA:2,0\nDA:5,0\nDA:6,0\nend_of_record\nTN:b\nSF:/x/a.c\nDA:2,3,hash\nend_of_record\n";
        let all = read(text, Path::new("/")).unwrap();
        let file = &all[Path::new("/x/a.c")];
        assert_eq!(file.lines.len(), 4);
        assert_eq!(file.ran.iter().copied().collect::<Vec<_>>(), [1, 2]);
        let functions: Vec<_> = file
            .functions
            .iter()
            .map(|((line, name, _), f)| (*line, name.as_str(), f.lines.clone(), f.ran))
            .collect();
        assert_eq!(
            functions,
            [
                (1, "main", vec![1, 2], true),
                (5, "f(int, int)", vec![5, 6], false)
            ]
        );
        assert!(read("hello", Path::new("/")).is_err());
    }
}
