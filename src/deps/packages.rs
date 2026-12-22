//! npm, Composer, Go modules, NuGet and Bundler.

use super::{DepHit, dev_hit, hit, is_test_tool};
use regex::Regex;
use std::sync::LazyLock;

/// Attributes come in any order, and a value may hold a `>` but never a `<`:
/// `<PackageReference Condition="$(V) > 6" Include="X" />`.
static NUGET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"Package(?:Reference|Version)\s[^<]*?\bInclude\s*=\s*["']([^"']+)"#).unwrap()
});
static XML_COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->").unwrap());
static GEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*gem\s+['"]([^'"]+)['"]"#).unwrap());
static GEMSPEC_DEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^\s*[\w.]+\.add_(development_|runtime_)?dependency[\s(]+(?:%q[<\[({])?['"]?([A-Za-z0-9_\-.]+)"#)
        .unwrap()
});

fn json_keys(content: &str, sections: &[&str]) -> Vec<String> {
    let Ok(value) = serde_json::from_str::<serde_json::Value>(content) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for s in sections {
        if let Some(obj) = value.get(*s).and_then(|v| v.as_object()) {
            out.extend(obj.keys().cloned());
        }
    }
    out
}

pub(super) fn npm(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    for k in json_keys(
        content,
        &["dependencies", "peerDependencies", "optionalDependencies"],
    ) {
        out.push(hit("npm", &k, rel));
    }
    for k in json_keys(content, &["devDependencies"]) {
        out.push(dev_hit("npm", &k, rel));
    }
    out
}

pub(super) fn composer(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    for (section, dev) in [("require", false), ("require-dev", true)] {
        for k in json_keys(content, &[section]) {
            if k != "php" && !k.starts_with("ext-") {
                out.push(DepHit {
                    dev,
                    ..hit("php", &k, rel)
                });
            }
        }
    }
    out
}

pub(super) fn go_mod(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    let mut in_block = false;
    for line in content.lines() {
        let line = line.trim();
        if line.starts_with("require (") || line == "require(" {
            in_block = true;
            continue;
        }
        if in_block && line.starts_with(')') {
            in_block = false;
            continue;
        }
        let spec = if in_block {
            Some(line)
        } else {
            line.strip_prefix("require ")
        };
        if let Some(spec) = spec
            && !spec.contains("// indirect")
            && let Some(module) = spec.split_whitespace().next()
            && !module.starts_with("//")
        {
            out.push(hit("go", module, rel));
        }
    }
    out
}

pub(super) fn nuget(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    let dev = rel.to_ascii_lowercase().contains("test");
    for c in NUGET.captures_iter(&XML_COMMENT.replace_all(content, "")) {
        out.push(DepHit {
            dev,
            ..hit("nuget", &c[1], rel)
        });
    }
    out
}

pub(super) fn gemspec(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    for c in GEMSPEC_DEP.captures_iter(content) {
        let dev = c.get(1).is_some_and(|m| m.as_str() == "development_") || is_test_tool(&c[2]);
        out.push(DepHit {
            dev,
            ..hit("ruby", &c[2], rel)
        });
    }
    out
}

pub(super) fn gemfile(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    let mut in_dev_group = false;
    for line in content.lines() {
        let t = line.trim();
        if t.starts_with("group ") && (t.contains(":development") || t.contains(":test")) {
            in_dev_group = true;
        } else if t == "end" {
            in_dev_group = false;
        }
        if let Some(c) = GEM.captures(line) {
            let dev = in_dev_group
                || is_test_tool(&c[1])
                || t.contains("group: :test")
                || t.contains("group: :development");
            out.push(DepHit {
                dev,
                ..hit("ruby", &c[1], rel)
            });
        }
    }
    out
}
