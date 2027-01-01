//! `pyproject.toml`, `Pipfile`, `setup.py` and `setup.cfg`.

use super::requirements::{is_dev_requirements, requirement_name};
use super::{DepHit, hit, is_test_tool};
use crate::cratemap::normalize;
use crate::graph::{dir_of, normalize_path};
use regex::Regex;
use std::collections::HashSet;
use std::sync::LazyLock;
use toml::{Table, Value};

static SETUP_KWARG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(install_requires|tests_require|extras_require)\s*=\s*([A-Za-z_]\w*|\[|\{|dict\()",
    )
    .unwrap()
});

pub(super) fn python(name: &str, rel: &str, dev: bool) -> DepHit {
    DepHit {
        dev: dev || is_test_tool(name),
        ..hit("python", name, rel)
    }
}

/// Follow `keys` down nested tables.
fn at<'a>(doc: &'a Table, keys: &[&str]) -> Option<&'a Value> {
    let (first, rest) = keys.split_first()?;
    rest.iter().try_fold(doc.get(*first)?, |v, k| v.get(k))
}

fn table<'a>(doc: &'a Table, keys: &[&str]) -> impl Iterator<Item = (&'a String, &'a Value)> {
    at(doc, keys)
        .and_then(Value::as_table)
        .into_iter()
        .flatten()
}

fn strings(value: Option<&Value>) -> Vec<&str> {
    match value {
        Some(Value::String(s)) => vec![s],
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect(),
        _ => Vec::new(),
    }
}

/// A folder of this repository or next to it: the project's own code, not a third party's.
fn is_local(source: &Value) -> bool {
    if let Some(sources) = source.as_array() {
        return sources.iter().any(is_local);
    }
    let folder = source.get("path").and_then(Value::as_str).is_some_and(|p| {
        ![".whl", ".zip", ".tar.gz"]
            .iter()
            .any(|archive| p.ends_with(archive))
    });
    folder || source.get("workspace").and_then(Value::as_bool) == Some(true)
}

/// `name = "^1"` tables: Poetry and Pipenv.
fn keyed(rel: &str, doc: &Table, keys: &[&str], dev: bool) -> Vec<DepHit> {
    table(doc, keys)
        .filter(|(name, value)| *name != "python" && !is_local(value))
        .map(|(name, _)| python(name, rel, dev))
        .collect()
}

pub(super) fn pyproject(rel: &str, content: &str) -> Vec<DepHit> {
    let Ok(doc) = content.parse::<Table>() else {
        return Vec::new();
    };
    let local: HashSet<String> = table(&doc, &["tool", "uv", "sources"])
        .filter(|(_, source)| is_local(source))
        .map(|(name, _)| normalize(name))
        .collect();
    let mut out = Vec::new();
    let mut list = |value: Option<&Value>, dev: bool| {
        out.extend(
            strings(value)
                .into_iter()
                .filter_map(requirement_name)
                .filter(|name| !local.contains(&normalize(name)))
                .map(|name| python(&name, rel, dev)),
        );
    };
    list(at(&doc, &["project", "dependencies"]), false);
    // An extra called `dev` or `test` is not something users install.
    for (extra, packages) in table(&doc, &["project", "optional-dependencies"]) {
        list(Some(packages), is_dev_requirements(extra));
    }
    for groups in [
        &["dependency-groups"][..],
        &["tool", "pdm", "dev-dependencies"],
    ] {
        for (_, packages) in table(&doc, groups) {
            list(Some(packages), true);
        }
    }
    list(at(&doc, &["tool", "uv", "dev-dependencies"]), true);
    // Where a hook of Hatch writes what `dynamic = ["dependencies"]` leaves out.
    for (_, hook) in table(&doc, &["tool", "hatch", "metadata", "hooks"]) {
        list(hook.get("dependencies"), false);
        let extras = hook.get("optional-dependencies").and_then(Value::as_table);
        for (extra, packages) in extras.into_iter().flatten() {
            list(Some(packages), is_dev_requirements(extra));
        }
    }

    let poetry = |keys: &[&str], dev| {
        let path: Vec<&str> = ["tool", "poetry"].iter().chain(keys).copied().collect();
        keyed(rel, &doc, &path, dev)
    };
    out.extend(poetry(&["dependencies"], false));
    out.extend(poetry(&["dev-dependencies"], true));
    // Poetry keeps groups for development; what users install goes in the main table.
    for (group, _) in table(&doc, &["tool", "poetry", "group"]) {
        out.extend(poetry(&["group", group, "dependencies"], true));
    }
    out
}

pub(super) fn pipfile(rel: &str, content: &str) -> Vec<DepHit> {
    let Ok(doc) = content.parse::<Table>() else {
        return Vec::new();
    };
    // Anything else is a package category of the user's own.
    doc.keys()
        .filter(|k| {
            !matches!(
                k.as_str(),
                "source" | "requires" | "scripts" | "pipenv" | "pipfile"
            )
        })
        .flat_map(|section| {
            let dev = section == "dev-packages" || is_dev_requirements(section);
            keyed(rel, &doc, &[section], dev)
        })
        .collect()
}

/// The name a `pyproject.toml` publishes.
pub(super) fn pyproject_name(content: &str) -> Option<String> {
    let doc = content.parse::<Table>().ok()?;
    at(&doc, &["project", "name"])
        .or_else(|| at(&doc, &["tool", "poetry", "name"]))?
        .as_str()
        .map(str::to_string)
}

/// Requirements files that `[tool.setuptools.dynamic]` or a `file:` directive of `setup.cfg`
/// reads, relative to the project, and whether each is for development only.
pub(super) fn requirement_files(rel: &str, file_name: &str, content: &str) -> Vec<(String, bool)> {
    let mut out = Vec::new();
    let mut push = |file: &str, dev: bool| {
        let file = file.trim();
        if !file.is_empty() && !file.contains("..") {
            out.push((normalize_path(&format!("{}/{file}", dir_of(rel))), dev));
        }
    };
    match file_name {
        // Most have nothing dynamic: do not parse those twice.
        "pyproject.toml" if content.contains("dynamic") => {
            let Ok(doc) = content.parse::<Table>() else {
                return out;
            };
            let dynamic = ["tool", "setuptools", "dynamic"];
            for file in strings(at(&doc, &dynamic).and_then(|d| d.get("dependencies")?.get("file")))
            {
                push(file, false);
            }
            let extras = at(&doc, &dynamic)
                .and_then(|d| d.get("optional-dependencies")?.as_table())
                .into_iter()
                .flatten();
            for (extra, source) in extras {
                for file in strings(source.get("file")) {
                    push(file, is_dev_requirements(extra));
                }
            }
        }
        "setup.cfg" => {
            for (dev, value) in setup_cfg_lists(content) {
                for file in value
                    .strip_prefix("file:")
                    .into_iter()
                    .flat_map(|files| files.split(','))
                {
                    push(file, dev);
                }
            }
        }
        _ => {}
    }
    out
}

/// `(section, key, value)` of an INI file. Indented lines continue the value above them.
fn ini(content: &str) -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = Vec::new();
    let mut section = "";
    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with(['#', ';']) {
            continue;
        }
        if line.starts_with([' ', '\t']) {
            if let Some((_, _, value)) = out.last_mut() {
                value.push('\n');
                value.push_str(trimmed);
            }
        } else if let Some(name) = trimmed.strip_prefix('[') {
            section = name.trim_end_matches(']').trim();
        } else if let Some((key, value)) = trimmed.split_once(['=', ':']) {
            out.push((
                section.to_string(),
                key.trim().to_string(),
                value.trim().to_string(),
            ));
        }
    }
    out
}

/// The dependency lists of a `setup.cfg`, and whether each is for development only.
fn setup_cfg_lists(content: &str) -> Vec<(bool, String)> {
    ini(content)
        .into_iter()
        .filter_map(|(section, key, value)| {
            let dev = match (section.as_str(), key.as_str()) {
                ("options", "install_requires") => false,
                ("options", "tests_require") => true,
                ("options.extras_require", extra) => is_dev_requirements(extra),
                _ => return None,
            };
            Some((dev, value.trim().to_string()))
        })
        .collect()
}

pub(super) fn setup_cfg(rel: &str, content: &str) -> Vec<DepHit> {
    // One requirement per line, or all of them on one line with `;` between them. Markers use
    // `;` too: `six; python_version<"3"` on one line is a requirement and a marker.
    let is_marker = |s: &str| {
        [
            "python_",
            "sys_platform",
            "platform_",
            "os_name",
            "extra ",
            "extra=",
            "implementation_",
        ]
        .iter()
        .any(|m| s.trim_start().starts_with(m))
    };
    let mut out = Vec::new();
    for (dev, value) in setup_cfg_lists(content) {
        if value.starts_with("file:") {
            continue;
        }
        let one_line = !value.contains('\n');
        out.extend(
            value
                .split(if one_line { ';' } else { '\n' })
                .filter(|s| !is_marker(s))
                .filter_map(requirement_name)
                .map(|name| python(&name, rel, dev)),
        );
    }
    out
}

/// The name a `setup.cfg` publishes, when it is written there.
pub(super) fn setup_cfg_name(content: &str) -> Option<String> {
    ini(content)
        .into_iter()
        .find(|(section, key, _)| section == "metadata" && key == "name")
        .map(|(_, _, name)| name)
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
                let dev = &c[1] == "tests_require" || is_dev_requirements(&extra);
                out.push(python(&name, rel, dev));
            }
        }
    }
    out
}
