//! npm, Composer, Go modules, NuGet and Bundler.

use super::{DepHit, hit, is_test_tool};
use regex::Regex;
use serde_json::{Map, Value};
use std::collections::HashSet;
use std::sync::LazyLock;

/// Attributes come in any order: `<PackageReference Version="1" Include="X" />`. The second
/// group is everything that says how the package is used, in attributes or child elements.
static NUGET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?s)<(Global)?PackageReference\s((?:[^>"']|"[^"]*"|'[^']*')*?(?:/>|>.*?</(?:Global)?PackageReference>))"#,
    )
    .unwrap()
});
static NUGET_INCLUDE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"\bInclude\s*=\s*["']([^"']+)"#).unwrap());
/// Assets kept from whoever uses the project: analyzers, source generators, build tools.
static NUGET_PRIVATE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?i)\bPrivateAssets\s*(?:=\s*["']|>)\s*all\b"#).unwrap());
static NUGET_CONFIG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"<package\s[^>]*?\bid\s*=\s*["']([^"']+)[^>]*>"#).unwrap());
pub(super) static XML_COMMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->").unwrap());
static GEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?:^|[\s{;])gem[\s(]+['"]([^'"]+)['"]"#).unwrap());
static GEMSPEC_DEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^\s*[\w.]+\.add_(development_|runtime_)?dependency[\s(]+(?:%q[<\[({])?['"]?([A-Za-z0-9_\-.]+)"#)
        .unwrap()
});
static RUBY_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:\bdo\s*(?:\|[^|]*\|)?|\{)\s*$").unwrap());
static RUBY_DEV: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"[:\[ ](development|tests?|ci|lint|docs?|rubocop|typecheck|typing)\b").unwrap()
});

fn json(content: &str) -> Option<Value> {
    serde_json::from_str(content).ok()
}

fn section<'a>(doc: &'a Value, name: &str) -> impl Iterator<Item = (&'a String, &'a Value)> {
    doc.get(name)
        .and_then(Value::as_object)
        .into_iter()
        .flat_map(Map::iter)
}

fn dep(ecosystem: &'static str, name: &str, rel: &str, dev: bool) -> DepHit {
    DepHit {
        dev,
        ..hit(ecosystem, name, rel)
    }
}

/// The `name` of a `package.json` or a `composer.json`.
pub(super) fn json_name(content: &str) -> Option<String> {
    Some(json(content)?.get("name")?.as_str()?.to_string())
}

pub(super) fn npm(rel: &str, content: &str) -> Vec<DepHit> {
    let Some(doc) = json(content) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (name, dev) in [
        ("dependencies", false),
        ("peerDependencies", false),
        ("optionalDependencies", false),
        ("devDependencies", true),
    ] {
        for (package, version) in section(&doc, name) {
            let version = version.as_str().unwrap_or("");
            // Another folder of this repository, not a third party's package.
            let local = ["workspace:", "file:", "link:", "portal:"]
                .iter()
                .any(|protocol| version.starts_with(protocol));
            if local {
                continue;
            }
            // `"old": "npm:real@^4"` installs `real`.
            let package = version
                .strip_prefix("npm:")
                .map_or(package.as_str(), |real| match real.rfind('@') {
                    Some(at) if at > 0 => &real[..at],
                    _ => real,
                });
            out.push(dep("npm", package, rel, dev));
        }
    }
    out
}

pub(super) fn composer(rel: &str, content: &str) -> Vec<DepHit> {
    let Some(doc) = json(content) else {
        return Vec::new();
    };
    [("require", false), ("require-dev", true)]
        .into_iter()
        .flat_map(|(name, dev)| section(&doc, name).map(move |(package, _)| (package, dev)))
        // Every package is `vendor/name`; the rest are requirements on PHP itself.
        .filter(|(package, _)| package.contains('/'))
        .map(|(package, dev)| dep("php", package, rel, dev))
        .collect()
}

/// The lines of a `go.mod` directive, written one by one or in a block.
fn go_directive<'a>(content: &'a str, name: &'a str) -> impl Iterator<Item = &'a str> {
    let mut in_block = false;
    content.lines().filter_map(move |line| {
        let line = line.trim();
        if in_block {
            in_block = !line.starts_with(')');
            return (in_block && !line.is_empty() && !line.starts_with("//")).then_some(line);
        }
        let rest = line.strip_prefix(name)?;
        let spec = rest.trim_start();
        if spec.starts_with('(') {
            in_block = true;
            return None;
        }
        (spec.len() < rest.len()).then_some(spec)
    })
}

pub(super) fn go_module(content: &str) -> Option<String> {
    let module = go_directive(content, "module").next()?;
    let module = module.split_whitespace().next()?;
    Some(module.trim_matches('"').to_string())
}

pub(super) fn go_mod(rel: &str, content: &str) -> Vec<DepHit> {
    // `replace x => ./x`: a module of this repository, or one next to it.
    let local: HashSet<&str> = go_directive(content, "replace")
        .filter_map(|spec| {
            let (module, target) = spec.split_once("=>")?;
            let target = target.trim();
            (target.starts_with(['.', '/'])).then(|| module.split_whitespace().next())?
        })
        .collect();
    // `tool x/cmd/y`: the module is there to be run with `go tool`.
    let tools: Vec<&str> = go_directive(content, "tool").collect();
    go_directive(content, "require")
        .filter(|spec| !spec.contains("// indirect"))
        .filter_map(|spec| spec.split_whitespace().next())
        .filter(|module| !local.contains(module))
        .map(|module| {
            let is_tool = tools.iter().any(|tool| {
                tool.strip_prefix(module)
                    .is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', ' ']))
            });
            dep("go", module, rel, is_tool)
        })
        .collect()
}

/// `PackageReference` items. The `PackageVersion` items of `Directory.Packages.props` only say
/// which version to use; the projects that use one reference it themselves.
pub(super) fn nuget(rel: &str, content: &str) -> Vec<DepHit> {
    let content = XML_COMMENT.replace_all(content, "");
    let tests = rel.to_ascii_lowercase().contains("test")
        || content.contains("<IsTestProject>true")
        || (!rel.ends_with(".props") && content.contains("\"Microsoft.NET.Test.Sdk\""));
    NUGET
        .captures_iter(&content)
        .filter_map(|c| {
            let name = NUGET_INCLUDE.captures(&c[2])?;
            // Global references are for tools every project runs, such as version stamping.
            let dev = tests || c.get(1).is_some() || NUGET_PRIVATE.is_match(&c[2]);
            Some(dep("nuget", &name[1], rel, dev))
        })
        .collect()
}

/// `packages.config`, from before `PackageReference`.
pub(super) fn nuget_config(rel: &str, content: &str) -> Vec<DepHit> {
    let tests = rel.to_ascii_lowercase().contains("test");
    NUGET_CONFIG
        .captures_iter(&XML_COMMENT.replace_all(content, ""))
        .map(|c| {
            let dev = tests || c[0].contains("developmentDependency=\"true\"");
            dep("nuget", &c[1], rel, dev)
        })
        .collect()
}

pub(super) fn gemspec(rel: &str, content: &str) -> Vec<DepHit> {
    GEMSPEC_DEP
        .captures_iter(content)
        .map(|c| {
            let dev = c.get(1).is_some_and(|m| m.as_str() == "development_") || is_test_tool(&c[2]);
            dep("ruby", &c[2], rel, dev)
        })
        .collect()
}

/// `group :test do`, `group: :development`, `groups: %i[development test]`.
fn is_dev_group(line: &str) -> bool {
    line.split_once("group")
        .is_some_and(|(_, names)| RUBY_DEV.is_match(names))
}

pub(super) fn gemfile(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    // One entry per open block: is what it holds for development only?
    let mut blocks: Vec<bool> = Vec::new();
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with('#') {
            continue;
        }
        if line == "}" || line.split(|c: char| !c.is_alphanumeric()).next() == Some("end") {
            blocks.pop();
            continue;
        }
        let dev = blocks.last() == Some(&true) || is_dev_group(line);
        let opens = RUBY_BLOCK.is_match(line)
            || ["if ", "unless ", "case ", "begin", "def "]
                .iter()
                .any(|k| line.starts_with(k));
        if opens {
            blocks.push(dev);
        }
        // `path:` points at a gem of this repository.
        if line.contains("path:") || line.contains(":path =>") {
            continue;
        }
        for c in GEM.captures_iter(line) {
            out.push(dep("ruby", &c[1], rel, dev || is_test_tool(&c[1])));
        }
    }
    out
}
