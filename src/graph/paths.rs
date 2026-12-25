//! Paths inside the project, always relative to its root and with `/` between segments.

pub fn strip_ext(rel: &str) -> &str {
    match rel.rfind('.') {
        Some(i) if !rel[i..].contains('/') && i > 0 && !rel[..i].ends_with('/') => &rel[..i],
        _ => rel,
    }
}

pub fn dir_of(rel: &str) -> &str {
    rel.rfind('/').map(|i| &rel[..i]).unwrap_or("")
}

pub(super) fn file_name(rel: &str) -> &str {
    rel.rsplit('/').next().unwrap_or(rel)
}

pub(super) fn join(dir: &str, spec: &str) -> String {
    if dir.is_empty() {
        spec.to_string()
    } else {
        format!("{dir}/{spec}")
    }
}

/// `spec` seen from `dir`, or `None` when it climbs out of the project. A leading `/` counts from
/// the root.
pub(crate) fn resolve(dir: &str, spec: &str) -> Option<String> {
    let mut parts: Vec<&str> = Vec::new();
    let dir = if spec.starts_with('/') { "" } else { dir };
    for segment in dir.split('/').chain(spec.split('/')) {
        match segment {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            s => parts.push(s),
        }
    }
    Some(parts.join("/"))
}

/// `a/b`, `a` and the root.
pub(super) fn ancestors(dir: &str) -> impl Iterator<Item = &str> {
    std::iter::successors(Some(dir), |d| (!d.is_empty()).then(|| dir_of(d)))
}

/// Resolve `.` and `..` segments.
pub fn normalize_path(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for seg in path.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            s => parts.push(s),
        }
    }
    parts.join("/")
}

pub(super) fn common_prefix_len(a: &str, b: &str) -> usize {
    a.bytes().zip(b.bytes()).take_while(|(x, y)| x == y).count()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_paths() {
        assert_eq!(normalize_path("src/./a/../b.h"), "src/b.h");
        assert_eq!(resolve("src/a", "../b.h").as_deref(), Some("src/b.h"));
        assert_eq!(resolve("src", "/b.h").as_deref(), Some("b.h"));
        assert_eq!(resolve("src", "..").as_deref(), Some(""));
        assert_eq!(resolve("src", "../../b.h"), None);
        assert_eq!(ancestors("a/b").collect::<Vec<_>>(), ["a/b", "a", ""]);
        assert_eq!(strip_ext("src/a.test.ts"), "src/a.test");
        assert_eq!(strip_ext(".bashrc"), ".bashrc");
    }
}
