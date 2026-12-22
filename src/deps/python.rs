//! Python: requirements files, `pyproject.toml`, `Pipfile` and `setup.py`.

use super::{DepHit, hit, is_test_tool};
use regex::Regex;
use std::sync::LazyLock;

static REQ_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([A-Za-z0-9][A-Za-z0-9._-]*)").unwrap());
/// `name @ https://…`: a PEP 508 direct reference still names its package.
static REQ_DIRECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*([A-Za-z0-9][A-Za-z0-9._-]*)\s*(?:\[[^\]]*\])?\s*@").unwrap()
});
static REQ_EGG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[#&]egg=([A-Za-z0-9][A-Za-z0-9._-]*)").unwrap());
static SETUP_KWARG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(install_requires|tests_require|extras_require)\s*=\s*([A-Za-z_]\w*|\[|\{|dict\()",
    )
    .unwrap()
});

/// requirements-dev.txt, requirements/test.txt, docs/requirements.txt…
fn is_dev_requirements(rel: &str) -> bool {
    // Whole words only: "services/pricing" is not CI.
    rel.to_ascii_lowercase()
        .split(['/', '-', '_', '.'])
        .any(|w| {
            matches!(
                w,
                "dev"
                    | "develop"
                    | "test"
                    | "tests"
                    | "testing"
                    | "doc"
                    | "docs"
                    | "lint"
                    | "linting"
                    | "ci"
                    | "typing"
                    | "bench"
            )
        })
}

/// The package a requirement line names. A URL, VCS link or local path names none, unless it
/// says so (`name @ git+https://…`, `…#egg=name`): reading `git+https://…` as a package `git`
/// would invent a dependency.
fn requirement_name(line: &str) -> Option<String> {
    let line = line.trim();
    let located = line.contains("://")
        || line.starts_with(['.', '/', '~', '\\'])
        || line.starts_with("file:")
        || line.ends_with(".whl")
        || line.ends_with(".tar.gz")
        || line.ends_with(".zip");
    if located {
        REQ_DIRECT
            .captures(line)
            .or_else(|| REQ_EGG.captures(line))
            .map(|c| c[1].to_string())
    } else {
        REQ_LINE.captures(line).map(|c| c[1].to_string())
    }
}

/// A file written by `pip-compile` or `uv pip compile` pins the whole tree. Keep only
/// the entries it says came from the input file rather than from another package.
fn direct_requirements(content: &str) -> String {
    let compiled = content
        .lines()
        .take(5)
        .any(|l| l.starts_with('#') && (l.contains("pip-compile") || l.contains("pip compile")));
    // Without `# via` notes there is no telling them apart.
    if !compiled || !content.contains("# via") {
        return content.to_string();
    }
    let mut out = String::new();
    let mut requirement = "";
    let mut in_via = false;
    let mut direct = false;
    for line in content.lines().chain(["end"]) {
        let trimmed = line.trim();
        if let Some(comment) = trimmed.strip_prefix('#') {
            let comment = comment.trim();
            let reason = comment.strip_prefix("via").map(str::trim);
            in_via |= reason.is_some();
            let reason = reason.unwrap_or(comment);
            direct |= in_via
                && (reason.starts_with("-r ")
                    || reason.contains("(pyproject.toml)")
                    || reason.contains("(setup.py)"));
        } else if !trimmed.starts_with("--") && !trimmed.is_empty() {
            if direct {
                out.push_str(requirement);
                out.push('\n');
            }
            requirement = line;
            in_via = false;
            direct = false;
        }
    }
    out
}

pub(super) fn toml_tables(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    let Ok(doc) = content.parse::<toml::Table>() else {
        return out;
    };
    let mut push_pep508 = |v: &toml::Value, dev: bool| {
        if let Some(c) = v.as_str().and_then(|s| REQ_LINE.captures(s)) {
            out.push(DepHit {
                dev,
                ..hit("python", &c[1], rel)
            });
        }
    };
    let arrays = |t: Option<&toml::Value>| -> Vec<toml::Value> {
        t.and_then(|v| v.as_table())
            .map(|tbl| {
                tbl.values()
                    .filter_map(|g| g.as_array())
                    .flatten()
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    };
    let project = doc.get("project");
    for v in project
        .and_then(|p| p.get("dependencies"))
        .and_then(|d| d.as_array())
        .into_iter()
        .flatten()
    {
        push_pep508(v, false);
    }
    // An extra called `dev` or `test` is not something users install.
    if let Some(extras) = project
        .and_then(|p| p.get("optional-dependencies"))
        .and_then(|o| o.as_table())
    {
        for (extra, list) in extras {
            for v in list.as_array().into_iter().flatten() {
                push_pep508(v, is_dev_requirements(extra));
            }
        }
    }
    for v in arrays(doc.get("dependency-groups")) {
        push_pep508(&v, true);
    }
    let poetry = doc.get("tool").and_then(|t| t.get("poetry"));
    let mut tables: Vec<(&toml::Table, bool)> = Vec::new();
    if let Some(t) = poetry
        .and_then(|p| p.get("dependencies"))
        .and_then(|d| d.as_table())
    {
        tables.push((t, false));
    }
    if let Some(t) = poetry
        .and_then(|p| p.get("dev-dependencies"))
        .and_then(|d| d.as_table())
    {
        tables.push((t, true));
    }
    if let Some(groups) = poetry
        .and_then(|p| p.get("group"))
        .and_then(|g| g.as_table())
    {
        for g in groups.values() {
            if let Some(t) = g.get("dependencies").and_then(|d| d.as_table()) {
                tables.push((t, true));
            }
        }
    }
    for (key, dev) in [("packages", false), ("dev-packages", true)] {
        if let Some(t) = doc.get(key).and_then(|d| d.as_table()) {
            tables.push((t, dev));
        }
    }
    for (table, dev) in tables {
        for key in table.keys().filter(|k| k.as_str() != "python") {
            out.push(DepHit {
                dev,
                ..hit("python", key, rel)
            });
        }
    }
    out
}

pub(super) fn requirements(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    let direct = direct_requirements(content);
    for line in direct.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('-') {
            continue;
        }
        if let Some(name) = requirement_name(line) {
            out.push(DepHit {
                dev: is_dev_requirements(rel),
                ..hit("python", &name, rel)
            });
        }
    }
    out
}

/// String literals inside the bracket that `src` opens with, each with the dict
/// key it sits under (empty outside a dict). Reads literals only: nothing is run.
fn py_strings(src: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    let mut key = String::new();
    let mut depth = 0usize;
    let mut chars = src.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '#' => while chars.next().is_some_and(|c| c != '\n') {},
            '[' | '{' | '(' => depth += 1,
            ']' | '}' | ')' => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    break;
                }
            }
            '"' | '\'' => {
                let mut s = String::new();
                while let Some(n) = chars.next() {
                    if n == c {
                        break;
                    }
                    if n == '\\' {
                        chars.next();
                    } else {
                        s.push(n);
                    }
                }
                while chars.peek().is_some_and(|c| c.is_whitespace()) {
                    chars.next();
                }
                if chars.peek() == Some(&':') {
                    key = s;
                } else {
                    out.push((key.clone(), s));
                }
            }
            _ => {}
        }
    }
    out
}

/// `install_requires`, `tests_require` and `extras_require` written as literals,
/// directly or through a variable.
pub(super) fn setup_py(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    for c in SETUP_KWARG.captures_iter(content) {
        let value = c.get(2).map_or("", |m| m.as_str());
        let start = if value.ends_with(['[', '{', '(']) {
            c.get(2).map(|m| m.end() - 1)
        } else {
            Regex::new(&format!(r"(?m)^{value}\s*=\s*[\[{{]"))
                .ok()
                .and_then(|re| re.find(content))
                .map(|m| m.end() - 1)
        };
        let Some(start) = start else { continue };
        for (extra, requirement) in py_strings(&content[start..]) {
            if let Some(name) = requirement_name(&requirement) {
                let dev =
                    &c[1] == "tests_require" || is_dev_requirements(&extra) || is_test_tool(&name);
                out.push(DepHit {
                    dev,
                    ..hit("python", &name, rel)
                });
            }
        }
    }
    out
}
