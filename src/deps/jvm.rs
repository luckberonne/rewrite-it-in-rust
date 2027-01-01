//! Maven, Gradle (scripts and version catalogs) and sbt.

use super::packages::XML_COMMENT;
use super::{DepHit, OwnPackage, hit, is_test_tool};
use crate::graph::strip_js_comments;
use regex::Regex;
use std::sync::LazyLock;

/// Blocks of a POM whose `<dependency>` entries are not the project's own dependencies:
/// version pins for children, and what build plugins need to run.
const POM_NOT_DEPS: &[&str] = &["dependencyManagement", "plugin", "exclusions"];
/// Everything below `<project>` that names artifacts other than the project.
const POM_OTHERS: &[&str] = &["parent", "dependencies", "build", "profiles", "reporting"];
static POM_DEP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<dependency>(.*?)</dependency>").unwrap());
static POM_ARTIFACT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<artifactId>\s*([^<\s]+)\s*</artifactId>").unwrap());
static POM_GROUP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"<groupId>\s*([^<\s]+)\s*</groupId>").unwrap());
static POM_PARENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)<parent>(.*?)</parent>").unwrap());
/// `"group:name:version"`, and what calls it: `platform(…)` imports versions, not code.
static GRADLE_COORD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"(?:\b(platform|enforcedPlatform|mavenBom)\s*\(?\s*)?["']([A-Za-z0-9_.\-]+):([A-Za-z0-9_.\-]+)(?::[^"'\s]*)?["']"#,
    )
    .unwrap()
});
/// `group: 'g', name: 'n'` and Kotlin's `group = "g", name = "n"`.
static GRADLE_MAP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"\bgroup\s*[:=]\s*["']([A-Za-z0-9_.\-]+)["']\s*,\s*name\s*[:=]\s*["']([A-Za-z0-9_.\-]+)["']"#,
    )
    .unwrap()
});
/// Gradle configurations (`implementation`, `testRuntimeOnly`, `kapt`…) and the
/// `module` key of a version catalog.
static GRADLE_CONFIG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)^\s*(?:\w*(?:implementation|api|compile|compileonly|runtime|runtimeonly|classpath|processor|ksp|kapt)\b|.*\bmodule\s*=)",
    )
    .unwrap()
});
/// `"org" %% "name" % version`; the configuration that may follow is read from what is left.
static SBT_MODULE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#""([\w.\-]+)"\s*%{1,3}\s*"([\w.\-]+)"\s*%"#).unwrap());
static SBT_TEST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"%\s*(?:Test\b|IntegrationTest\b|"[^"]*\b(?:test|it)\b[^"]*")"#).unwrap()
});

fn maven(group: &str, name: &str, rel: &str, dev: bool) -> DepHit {
    DepHit {
        dev: dev || is_test_tool(name),
        group: group.to_string(),
        ..hit("maven", name, rel)
    }
}

/// A "bill of materials" lists versions for other modules and has no code of its own.
fn is_bom(name: &str) -> bool {
    name == "bom" || name.ends_with("-bom") || name.ends_with("-dependencies")
}

/// The XML without these elements and what they contain.
fn without(xml: &str, elements: &[&str]) -> String {
    let mut out = xml.to_string();
    for name in elements {
        let (open, close) = (format!("<{name}>"), format!("</{name}>"));
        let mut kept = String::with_capacity(out.len());
        let mut rest = out.as_str();
        while let Some((before, inside)) = rest.split_once(&open) {
            let Some((_, after)) = inside.split_once(&close) else {
                break;
            };
            kept.push_str(before);
            rest = after;
        }
        kept.push_str(rest);
        out = kept;
    }
    out
}

/// The groupId of a POM, its own or the one it takes from its parent.
fn pom_group(content: &str) -> Option<String> {
    let parent = || {
        POM_GROUP
            .captures(&POM_PARENT.captures(content)?[1])
            .map(|c| c[1].to_string())
    };
    POM_GROUP
        .captures(&without(content, POM_OTHERS))
        .map(|c| c[1].to_string())
        .or_else(parent)
}

pub(super) fn pom_package(content: &str) -> Option<OwnPackage> {
    let content = without(&XML_COMMENT.replace_all(content, ""), POM_NOT_DEPS);
    let own = without(&content, POM_OTHERS);
    Some(OwnPackage {
        ecosystem: "maven",
        name: POM_ARTIFACT.captures(&own)?[1].to_string(),
        group: pom_group(&content)?,
    })
}

pub(super) fn pom(rel: &str, content: &str) -> Vec<DepHit> {
    let content = without(&XML_COMMENT.replace_all(content, ""), POM_NOT_DEPS);
    let own_group = pom_group(&content).unwrap_or_default();
    let mut out = Vec::new();
    for block in POM_DEP.captures_iter(&content) {
        let Some(artifact) = POM_ARTIFACT.captures(&block[1]) else {
            continue;
        };
        // `${project.artifactId}` is the project itself.
        if artifact[1].contains('$') {
            continue;
        }
        let group = POM_GROUP.captures(&block[1]);
        let group = match group.as_ref().map_or("", |g| &g[1]) {
            "${project.groupId}"
            | "${pom.groupId}"
            | "${groupId}"
            | "${project.parent.groupId}" => &own_group,
            g => g,
        };
        let dev = block[1].contains("<scope>test</scope>");
        out.push(maven(group, &artifact[1], rel, dev));
    }
    out
}

/// `[libraries]` of a Gradle version catalog, in any of its spellings. Bundles only group
/// libraries that are already listed there.
pub(super) fn version_catalog(rel: &str, content: &str) -> Vec<DepHit> {
    let Ok(doc) = content.parse::<toml::Table>() else {
        return Vec::new();
    };
    let libraries = doc.get("libraries").and_then(toml::Value::as_table);
    let mut out = Vec::new();
    for (alias, value) in libraries.into_iter().flatten() {
        let text = |key: &str| value.get(key).and_then(toml::Value::as_str);
        let coordinate = value.as_str().or_else(|| text("module"));
        let (group, name) = match coordinate.and_then(|c| c.split_once(':')) {
            Some((group, rest)) => (group, rest.split(':').next().unwrap_or(rest)),
            None => match (text("group"), text("name")) {
                (Some(group), Some(name)) => (group, name),
                _ => continue,
            },
        };
        if is_bom(name) {
            continue;
        }
        let dev = alias.to_ascii_lowercase().contains("test")
            || group.starts_with("androidx.test")
            // What the build runs, and no program: a plugin declared as a library, a benchmark.
            || name.ends_with("gradle-plugin")
            || name.ends_with(".gradle.plugin")
            || group == "org.openjdk.jmh"
            || name.contains("test");
        out.push(maven(group, name, rel, dev));
    }
    out
}

/// What the `{ … }` blocks around a statement say about the coordinates in it.
#[derive(Clone, Copy, Default)]
struct Block {
    /// `constraints { … }` and the like: versions to use if something else asks for the module.
    pins: bool,
    /// Test source sets and what the build itself runs on.
    dev: bool,
}

impl Block {
    fn inside(self, header: &str) -> Block {
        let words: Vec<&str> = header.split(|c: char| !c.is_alphanumeric()).collect();
        let has = |names: &[&str]| words.iter().any(|w| names.contains(w));
        let pins = &["constraints", "dependencyManagement", "resolutionStrategy"];
        let dev = &["buildscript", "pluginManagement", "test", "testing"];
        Block {
            pins: self.pins || has(pins),
            dev: self.dev || has(dev) || words.iter().any(|w| w.ends_with("Test")),
        }
    }
}

/// The statements of a Gradle script, each with the blocks it is in. A call whose arguments
/// span lines is one statement.
fn gradle_statements(content: &str) -> Vec<(Block, String)> {
    let code = strip_js_comments(content);
    let mut out = Vec::new();
    let mut stack = vec![Block::default()];
    let mut text = String::new();
    let mut parens = 0usize;
    let mut quote = None;
    for c in code.chars() {
        let current = stack.last().copied().unwrap_or_default();
        match (quote, c) {
            (Some(q), c) if c == q || c == '\n' => quote = None,
            (Some(_), _) => {}
            (None, '"' | '\'') => quote = Some(c),
            (None, '(' | '[') => parens += 1,
            (None, ')' | ']') => parens = parens.saturating_sub(1),
            _ => {}
        }
        let ends = match c {
            '{' | '}' => quote.is_none(),
            '\n' => parens == 0,
            _ => false,
        };
        if !ends {
            text.push(c);
            continue;
        }
        let statement = std::mem::take(&mut text);
        match c {
            '{' => {
                stack.push(current.inside(&statement));
                parens = 0;
            }
            '}' if stack.len() > 1 => {
                stack.pop();
            }
            _ => {}
        }
        out.push((current, statement));
    }
    out.push((stack.last().copied().unwrap_or_default(), text));
    out
}

pub(super) fn gradle(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    for (block, statement) in gradle_statements(content) {
        if block.pins {
            continue;
        }
        let configuration = statement
            .trim_start()
            .split(|c: char| !c.is_alphanumeric())
            .find(|w| !w.is_empty())
            .unwrap_or("");
        let dev = block.dev
            || configuration.to_ascii_lowercase().starts_with("test")
            || configuration.contains("Test");
        for c in GRADLE_COORD.captures_iter(&statement) {
            // `"-Xlint:-serial"` is a compiler flag, `"db.local:5432"` an address, and `"a:b"`
            // is only a dependency when it looks like one.
            let (group, name) = (&c[2], &c[3]);
            let looks_like_coordinate = (group.contains('.') || GRADLE_CONFIG.is_match(&statement))
                && !group.starts_with('-')
                && name.contains(|c: char| c.is_ascii_alphabetic());
            if looks_like_coordinate && c.get(1).is_none() && !is_bom(name) {
                out.push(maven(group, name, rel, dev));
            }
        }
        for c in GRADLE_MAP.captures_iter(&statement) {
            if !is_bom(&c[2]) {
                out.push(maven(&c[1], &c[2], rel, dev));
            }
        }
    }
    out
}

/// `build.sbt` and `project/Dependencies.scala`.
pub(super) fn sbt(rel: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    let mut depth = 0i32;
    // Depth at which a `dependencyOverrides` list was opened: like Gradle's constraints, it
    // only pins versions.
    let mut pins: Option<i32> = None;
    for line in strip_js_comments(content).lines() {
        if pins.is_none() && line.contains("dependencyOverrides") {
            pins = Some(depth);
        }
        // Plugins run in the compiler or in sbt, not in the program.
        let plugin = ["addSbtPlugin", "addCompilerPlugin", "compilerPlugin"]
            .iter()
            .any(|call| line.contains(call));
        if pins.is_none() && !plugin {
            let found: Vec<_> = SBT_MODULE.captures_iter(line).collect();
            for (i, c) in found.iter().enumerate() {
                let from = c.get(0).map_or(0, |m| m.end() - 1);
                let to = found
                    .get(i + 1)
                    .and_then(|next| next.get(0))
                    .map_or(line.len(), |m| m.start());
                let dev = SBT_TEST.is_match(&line[from..to]);
                out.push(maven(&c[1], &c[2], rel, dev));
            }
        }
        for c in line.chars() {
            match c {
                '(' => depth += 1,
                ')' => depth -= 1,
                _ => {}
            }
        }
        if pins.is_some_and(|opened| depth <= opened) {
            pins = None;
        }
    }
    out
}

/// Is this Gradle file one that declares dependencies, rather than plugins and modules?
pub(super) fn is_gradle_script(file_name: &str) -> bool {
    let stem = file_name
        .strip_suffix(".gradle.kts")
        .or_else(|| file_name.strip_suffix(".gradle"));
    stem.is_some_and(|s| !matches!(s, "settings" | "init"))
}

/// The files sbt reads dependencies from. `project/*.sbt` holds the plugins of the build.
pub(super) fn is_sbt_file(rel: &str) -> bool {
    let (dir, file) = rel.rsplit_once('/').unwrap_or(("", rel));
    let in_project = dir.rsplit('/').next() == Some("project");
    (file.ends_with(".sbt") && !in_project) || (file == "Dependencies.scala" && in_project)
}
