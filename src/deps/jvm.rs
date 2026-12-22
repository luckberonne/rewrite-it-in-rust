//! Maven and Gradle, scripts and version catalogs.

use super::{DepHit, hit, is_test_tool};
use crate::graph::strip_js_comments;
use regex::Regex;
use std::sync::LazyLock;

/// Blocks of a POM whose `<dependency>` entries are not the project's own dependencies:
/// version pins for children, and what build plugins need to run.
static POM_NOT_DEPS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?s)<dependencyManagement>.*?</dependencyManagement>|<plugin>.*?</plugin>|<!--.*?-->",
    )
    .unwrap()
});
static POM_DEP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<dependency>(.*?)</dependency>").unwrap());
static POM_ARTIFACT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<artifactId>\s*([^<\s]+)\s*</artifactId>").unwrap());
static GRADLE_COORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"["']([A-Za-z0-9_.\-]+):([A-Za-z0-9_.\-]+)(?::[^"'\s]*)?["']"#).unwrap()
});
/// Gradle configurations (`implementation`, `testRuntimeOnly`, `kapt`…) and the
/// `module` key of a version catalog.
static GRADLE_CONFIG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*(?:\w*(?:implementation|api|compile|compileonly|runtime|runtimeonly|classpath|processor|ksp|kapt)\b|.*\bmodule\s*=)",
    )
    .unwrap()
});

/// `[libraries]` of a Gradle version catalog, in any of its spellings.
pub(super) fn version_catalog(rel: &str, content: &str) -> Vec<DepHit> {
    let Ok(doc) = content.parse::<toml::Table>() else {
        return Vec::new();
    };
    let Some(libraries) = doc.get("libraries").and_then(|l| l.as_table()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (alias, value) in libraries {
        let text = |key: &str| value.get(key).and_then(|v| v.as_str());
        let coordinate = value.as_str().or_else(|| text("module"));
        let (group, name) = match coordinate.and_then(|c| c.split_once(':')) {
            Some((group, rest)) => (group, rest.split(':').next().unwrap_or(rest)),
            None => match (text("group"), text("name")) {
                (Some(group), Some(name)) => (group, name),
                _ => continue,
            },
        };
        let dev = alias.to_ascii_lowercase().contains("test")
            || group.starts_with("androidx.test")
            || name.contains("test")
            || is_test_tool(name);
        out.push(DepHit {
            dev,
            ..hit("maven", name, rel)
        });
    }
    out
}

pub(super) fn pom(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    let content = POM_NOT_DEPS.replace_all(content, "");
    for block in POM_DEP.captures_iter(&content) {
        if let Some(a) = POM_ARTIFACT.captures(&block[1]) {
            // `${project.artifactId}` is the project itself.
            if a[1].contains('$') {
                continue;
            }
            let dev = block[1].contains("<scope>test</scope>") || is_test_tool(&a[1]);
            out.push(DepHit {
                dev,
                ..hit("maven", &a[1], rel)
            });
        }
    }
    out
}

pub(super) fn gradle(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    for line in strip_js_comments(content).lines() {
        let dev = line.trim_start().to_ascii_lowercase().starts_with("test")
            || line.contains("androidTest")
            || line.contains("testImplementation");
        for c in GRADLE_COORD.captures_iter(line) {
            // `"-Xlint:-serial"` is a compiler flag, and `"a:b"` is only a
            // dependency when it looks like one.
            let group = &c[1];
            let looks_like_coordinate = group.contains('.') || GRADLE_CONFIG.is_match(line);
            if group.starts_with('-') || !looks_like_coordinate {
                continue;
            }
            out.push(DepHit {
                dev,
                ..hit("maven", &c[2], rel)
            });
        }
    }
    out
}
