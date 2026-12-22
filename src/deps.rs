//! Third-party dependency detection from manifests and imports.

use crate::graph::strip_js_comments;
use regex::Regex;
use std::sync::LazyLock;

/// A dependency name found somewhere in the project.
#[derive(Debug, Clone)]
pub struct DepHit {
    pub ecosystem: &'static str,
    pub name: String,
    pub source: String,
    /// Declared in a manifest (as opposed to guessed from an import/include).
    pub declared: bool,
    /// Development/test/docs-only dependency (devDependencies, dependency groups, test scope…).
    pub dev: bool,
}

/// Build system / package manager markers, by file name.
pub fn build_system(file_name: &str) -> Option<&'static str> {
    Some(match file_name {
        "CMakeLists.txt" => "CMake",
        "Makefile" | "makefile" | "GNUmakefile" => "Make",
        "meson.build" => "Meson",
        "configure.ac" | "configure.in" => "Autotools",
        "BUILD" | "BUILD.bazel" | "WORKSPACE" | "MODULE.bazel" => "Bazel",
        "BUCK" => "Buck2",
        "SConstruct" => "SCons",
        "conanfile.txt" | "conanfile.py" => "Conan",
        "vcpkg.json" => "vcpkg",
        "build.zig" => "Zig build",
        "pyproject.toml" => "pyproject",
        "setup.py" => "setuptools",
        "Pipfile" => "Pipenv",
        "poetry.lock" => "Poetry",
        "uv.lock" => "uv",
        "package.json" => "npm",
        "pnpm-lock.yaml" => "pnpm",
        "yarn.lock" => "Yarn",
        "bun.lockb" | "bun.lock" => "Bun",
        "deno.json" | "deno.jsonc" => "Deno",
        "go.mod" => "Go modules",
        "pom.xml" => "Maven",
        "build.gradle" | "build.gradle.kts" | "settings.gradle" | "settings.gradle.kts" => "Gradle",
        "build.sbt" => "sbt",
        "Gemfile" => "Bundler",
        "composer.json" => "Composer",
        "Package.swift" => "SwiftPM",
        // Always inside a `.xcodeproj` folder.
        "project.pbxproj" => "Xcode",
        "mix.exs" => "Mix",
        "rebar.config" => "rebar3",
        "pubspec.yaml" => "pub",
        "Cargo.toml" => "Cargo",
        _ if file_name.ends_with(".csproj") || file_name.ends_with(".sln") => ".NET",
        _ if file_name.ends_with(".vcxproj") => "MSBuild (C++)",
        _ if file_name.ends_with(".xcodeproj") => "Xcode",
        _ => return None,
    })
}

/// Whether a file name is a manifest we know how to read.
pub fn is_manifest(file_name: &str) -> bool {
    matches!(
        file_name,
        "pyproject.toml"
            | "Pipfile"
            | "package.json"
            | "go.mod"
            | "pom.xml"
            | "build.gradle"
            | "build.gradle.kts"
            | "libs.versions.toml"
            | "Gemfile"
            | "setup.py"
            | "composer.json"
            | "CMakeLists.txt"
            | "conanfile.txt"
            | "conanfile.py"
            | "vcpkg.json"
            | "meson.build"
            | "Makefile"
            | "makefile"
            | "GNUmakefile"
            | "Directory.Packages.props"
    ) || (file_name.starts_with("requirements") && file_name.ends_with(".txt"))
        || file_name.ends_with(".gemspec")
        || file_name.ends_with(".csproj")
        || file_name.ends_with(".fsproj")
}

static REQ_LINE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^\s*([A-Za-z0-9][A-Za-z0-9._-]*)").unwrap());
/// `name @ https://…`: a PEP 508 direct reference still names its package.
static REQ_DIRECT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"^\s*([A-Za-z0-9][A-Za-z0-9._-]*)\s*(?:\[[^\]]*\])?\s*@").unwrap()
});
static REQ_EGG: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"[#&]egg=([A-Za-z0-9][A-Za-z0-9._-]*)").unwrap());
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
/// Attributes come in any order, and a value may hold a `>`:
/// `<PackageReference Condition="$(V) > 6" Include="X" />`.
static NUGET: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r#"Package(?:Reference|Version)\s(?:[^>"']|"[^"]*"|'[^']*')*?\bInclude\s*=\s*["']([^"']+)"#,
    )
    .unwrap()
});
static XML_COMMENT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?s)<!--.*?-->").unwrap());
/// `#[[ … ]]`, or `#[=[ … ]=]` when the text holds a `]]`.
static CMAKE_BLOCK_COMMENT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?s)#\[\[.*?\]\]|#\[=+\[.*?\]=+\]").unwrap());
static GEM: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*gem\s+['"]([^'"]+)['"]"#).unwrap());
static GEMSPEC_DEP: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?m)^\s*[\w.]+\.add_(development_|runtime_)?dependency[\s(]+(?:%q[<\[({])?['"]?([A-Za-z0-9_\-.]+)"#)
        .unwrap()
});
static SETUP_KWARG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b(install_requires|tests_require|extras_require)\s*=\s*([A-Za-z_]\w*|\[|\{|dict\()",
    )
    .unwrap()
});
static CMAKE_FIND: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)find_package\s*\(\s*([A-Za-z0-9_\-]+)").unwrap());
static CMAKE_PKG: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?i)pkg_check_modules\s*\(\s*\w+\s+(?:REQUIRED\s+|QUIET\s+|IMPORTED_TARGET\s+)*([^)]+)\)",
    )
    .unwrap()
});
static CONAN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)["']?([A-Za-z0-9_\-.]+)/\[?[0-9]"#).unwrap());
static MESON_DEP: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"dependency\s*\(\s*['"]([^'"]+)['"]"#).unwrap());
static MAKE_LIB: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:^|\s)-l([A-Za-z0-9_+\-]+)").unwrap());

/// Drop `#` comments, leaving a `#` inside quotes alone. Quotes end with the line: an apostrophe
/// in a recipe must not swallow the rest of the file.
fn strip_hash_comments(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.split_inclusive('\n') {
        let mut quote = None;
        let mut chars = line.char_indices();
        let mut end = line.len();
        while let Some((i, c)) = chars.next() {
            match (quote, c) {
                (_, '\\') => {
                    chars.next();
                }
                (Some(q), c) if c == q => quote = None,
                (None, '"' | '\'') => quote = Some(c),
                (None, '#') => {
                    end = i;
                    break;
                }
                _ => {}
            }
        }
        out.push_str(&line[..end]);
        if end < line.len() {
            out.push('\n');
        }
    }
    out
}

fn hit(ecosystem: &'static str, name: &str, source: &str) -> DepHit {
    DepHit {
        ecosystem,
        name: name.trim().to_string(),
        source: source.to_string(),
        declared: true,
        dev: false,
    }
}

fn dev_hit(ecosystem: &'static str, name: &str, source: &str) -> DepHit {
    DepHit {
        dev: true,
        ..hit(ecosystem, name, source)
    }
}

/// Test and lint tools that are often declared without a test scope or group.
fn is_test_tool(name: &str) -> bool {
    matches!(
        name,
        "junit"
            | "junit-jupiter"
            | "mockito-core"
            | "testng"
            | "assertj-core"
            | "truth"
            | "rake"
            | "rspec"
            | "rubocop"
            | "minitest"
    )
}

/// Things CMake looks for to build or document the project, not libraries it links.
fn is_build_tool(name: &str) -> bool {
    matches!(
        name,
        "PkgConfig"
            | "Threads"
            | "Java"
            | "JNI"
            | "Python"
            | "Python2"
            | "Python3"
            | "PythonInterp"
            | "PythonLibs"
            | "Perl"
            | "Ruby"
            | "Git"
            | "Doxygen"
            | "Sphinx"
            | "Flake8"
            | "codecov"
    )
}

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

/// The package a manifest publishes, if it names one.
pub fn own_package(file_name: &str, content: &str) -> Option<(&'static str, String)> {
    match file_name {
        "package.json" => serde_json::from_str::<serde_json::Value>(content)
            .ok()?
            .get("name")?
            .as_str()
            .map(|n| ("npm", n.to_string())),
        "pyproject.toml" => content
            .parse::<toml::Table>()
            .ok()?
            .get("project")?
            .get("name")?
            .as_str()
            .map(|n| ("python", n.to_string())),
        f => f.strip_suffix(".gemspec").map(|n| ("ruby", n.to_string())),
    }
}

/// `[libraries]` of a Gradle version catalog, in any of its spellings.
fn parse_version_catalog(rel: &str, content: &str) -> Vec<DepHit> {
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

/// Parse a manifest file into dependency names.
pub fn parse_manifest(rel: &str, file_name: &str, content: &str) -> Vec<DepHit> {
    let mut out = Vec::new();
    match file_name {
        "pyproject.toml" | "Pipfile" => {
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
        }
        f if f.starts_with("requirements") && f.ends_with(".txt") => {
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
        }
        "package.json" => {
            for k in json_keys(
                content,
                &["dependencies", "peerDependencies", "optionalDependencies"],
            ) {
                out.push(hit("npm", &k, rel));
            }
            for k in json_keys(content, &["devDependencies"]) {
                out.push(dev_hit("npm", &k, rel));
            }
        }
        "composer.json" => {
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
        }
        "vcpkg.json" => {
            if let Ok(v) = serde_json::from_str::<serde_json::Value>(content) {
                for d in v
                    .get("dependencies")
                    .and_then(|d| d.as_array())
                    .into_iter()
                    .flatten()
                {
                    let name = d
                        .as_str()
                        .or_else(|| d.get("name").and_then(|n| n.as_str()));
                    if let Some(name) = name {
                        out.push(hit("c", name, rel));
                    }
                }
            }
        }
        "go.mod" => {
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
        }
        "pom.xml" => {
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
        }
        "libs.versions.toml" => out = parse_version_catalog(rel, content),
        "build.gradle" | "build.gradle.kts" => {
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
        }
        f if f.ends_with(".csproj")
            || f.ends_with(".fsproj")
            || f == "Directory.Packages.props" =>
        {
            let dev = rel.to_ascii_lowercase().contains("test");
            for c in NUGET.captures_iter(&XML_COMMENT.replace_all(content, "")) {
                out.push(DepHit {
                    dev,
                    ..hit("nuget", &c[1], rel)
                });
            }
        }
        "setup.py" => out = parse_setup_py(rel, content),
        f if f.ends_with(".gemspec") => {
            for c in GEMSPEC_DEP.captures_iter(content) {
                let dev =
                    c.get(1).is_some_and(|m| m.as_str() == "development_") || is_test_tool(&c[2]);
                out.push(DepHit {
                    dev,
                    ..hit("ruby", &c[2], rel)
                });
            }
        }
        "Gemfile" => {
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
        }
        "CMakeLists.txt" => {
            let content = strip_hash_comments(&CMAKE_BLOCK_COMMENT.replace_all(content, ""));
            for c in CMAKE_FIND.captures_iter(&content) {
                if !is_build_tool(&c[1]) {
                    out.push(hit("c", &c[1], rel));
                }
            }
            for c in CMAKE_PKG.captures_iter(&content) {
                for module in c[1].split_whitespace() {
                    let name = module
                        .split(['>', '<', '='])
                        .next()
                        .unwrap_or(module)
                        .trim();
                    if !name.is_empty() {
                        out.push(hit("c", name, rel));
                    }
                }
            }
        }
        "conanfile.txt" | "conanfile.py" => {
            for c in CONAN.captures_iter(&strip_hash_comments(content)) {
                out.push(hit("c", &c[1], rel));
            }
        }
        "meson.build" => {
            for c in MESON_DEP.captures_iter(&strip_hash_comments(content)) {
                out.push(hit("c", &c[1], rel));
            }
        }
        "Makefile" | "makefile" | "GNUmakefile" => {
            for c in MAKE_LIB.captures_iter(&strip_hash_comments(content)) {
                let mut d = hit("c", &c[1], rel);
                // -lm, -ldl… are noise unless they map to something.
                d.declared = false;
                out.push(d);
            }
        }
        _ => {}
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
fn parse_setup_py(rel: &str, content: &str) -> Vec<DepHit> {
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

/// Candidate crate-map keys for a system include, most specific first.
/// `boost/asio.hpp` -> [`boost/asio`, `boost`]; `curl/curl.h` -> [`curl`]; `zlib.h` -> [`zlib`].
pub fn include_keys(include: &str) -> Vec<String> {
    let lower = include.to_ascii_lowercase();
    let parts: Vec<&str> = lower.split('/').collect();
    let strip = |s: &str| -> String {
        let s = s.split('.').next().unwrap_or(s);
        s.to_string()
    };
    let mut keys = Vec::new();
    if parts.len() >= 2 {
        keys.push(format!("{}/{}", parts[0], strip(parts[1])));
        keys.push(parts[0].to_string());
    } else {
        keys.push(strip(parts[0]));
    }
    keys
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(hits: &[DepHit]) -> Vec<String> {
        hits.iter().map(|h| h.name.clone()).collect()
    }

    #[test]
    fn urls_and_paths_are_not_package_names() {
        let req = "git+https://github.com/org/tool.git@v1#egg=tool\nhttps://example.com/pkg-1.0.whl\n./vendor/lib\nfancy @ git+https://github.com/org/fancy\nrequests\n";
        assert_eq!(
            names(&parse_manifest("requirements.txt", "requirements.txt", req)),
            ["tool", "fancy", "requests"]
        );
        let setup =
            "setup(install_requires=['lib @ https://x/lib.zip', 'git+https://x/y.git', 'six'])";
        assert_eq!(
            names(&parse_manifest("setup.py", "setup.py", setup)),
            ["lib", "six"]
        );
    }

    #[test]
    fn pom_counts_only_the_project_dependencies() {
        let pom = "<project><dependencyManagement><dependencies><dependency><artifactId>pinned-only</artifactId></dependency></dependencies></dependencyManagement>\
<dependencies><dependency><artifactId>guava</artifactId></dependency><!-- <dependency><artifactId>old</artifactId></dependency> --></dependencies>\
<build><plugins><plugin><artifactId>maven-shade-plugin</artifactId><dependencies><dependency><artifactId>plugin-helper</artifactId></dependency></dependencies></plugin></plugins></build></project>";
        assert_eq!(names(&parse_manifest("pom.xml", "pom.xml", pom)), ["guava"]);
    }

    #[test]
    fn parses_python_manifests() {
        let req = "# comment\nrequests==2.31\n-r other.txt\nnumpy>=1.26 ; python_version>'3.8'\nFlask[async]\n";
        assert_eq!(
            names(&parse_manifest("requirements.txt", "requirements.txt", req)),
            ["requests", "numpy", "Flask"]
        );
        let pyproject = "[project]\nname='x'\ndependencies=['httpx>=0.27','pydantic']\n[tool.poetry.dependencies]\npython='^3.11'\nclick='^8'\n";
        let got = names(&parse_manifest(
            "pyproject.toml",
            "pyproject.toml",
            pyproject,
        ));
        assert_eq!(got, ["httpx", "pydantic", "click"]);
    }

    #[test]
    fn parses_other_manifests() {
        let pkg = r#"{"dependencies":{"express":"^4"},"devDependencies":{"jest":"^29"}}"#;
        let hits = parse_manifest("package.json", "package.json", pkg);
        assert!(!hits[0].dev && hits[1].dev);
        assert_eq!(
            names(&parse_manifest("package.json", "package.json", pkg)),
            ["express", "jest"]
        );
        let gomod = "module x\n\ngo 1.22\n\nrequire (\n\tgithub.com/spf13/cobra v1.8.0\n\tgolang.org/x/sync v0.7.0 // indirect\n)\nrequire github.com/google/uuid v1.6.0\n";
        assert_eq!(
            names(&parse_manifest("go.mod", "go.mod", gomod)),
            ["github.com/spf13/cobra", "github.com/google/uuid"]
        );
        let cmake = "find_package(CURL REQUIRED)\nfind_package(OpenSSL)\npkg_check_modules(DEPS REQUIRED zlib>=1.2 sqlite3)\n";
        assert_eq!(
            names(&parse_manifest("CMakeLists.txt", "CMakeLists.txt", cmake)),
            ["CURL", "OpenSSL", "zlib", "sqlite3"]
        );
        let pom = "<dependencies><dependency><groupId>com.google.guava</groupId><artifactId>guava</artifactId></dependency></dependencies>";
        assert_eq!(names(&parse_manifest("pom.xml", "pom.xml", pom)), ["guava"]);
        let gradle = "dependencies {\n implementation(\"com.squareup.okhttp3:okhttp:4.12.0\")\n testImplementation 'junit:junit:4.13'\n}";
        assert_eq!(
            names(&parse_manifest("build.gradle", "build.gradle", gradle)),
            ["okhttp", "junit"]
        );
        let csproj = r#"<PackageReference Include="Newtonsoft.Json" Version="13.0.3" />"#;
        assert_eq!(
            names(&parse_manifest("a.csproj", "a.csproj", csproj)),
            ["Newtonsoft.Json"]
        );
    }

    #[test]
    fn commented_out_dependencies_do_not_count() {
        let found = |file: &str, content: &str| names(&parse_manifest(file, file, content));
        assert_eq!(
            found(
                "CMakeLists.txt",
                "# find_package(CURL)\n#[[ find_package(ZLIB)\n find_package(PNG) ]]\n#[=[ [[x]]\n find_package(LibXml2)\n]=]\nmessage(\"a # b\") # it's\nfind_package(OpenSSL) # find_package(SQLite3)\n"
            ),
            ["OpenSSL"]
        );
        assert_eq!(
            found(
                "build.gradle",
                "repositories { maven { url 'https://x.org/m2' } }\n// implementation 'com.squareup.okhttp3:okhttp:4'\n/* api 'a.b:old:1'\n api 'a.b:older:1' */\nimplementation 'com.google.guava:guava:33' // api 'a.b:c:1'\n"
            ),
            ["guava"]
        );
        assert_eq!(
            found("meson.build", "# dependency('zlib')\ndependency('sdl2')\n"),
            ["sdl2"]
        );
        assert_eq!(
            found(
                "conanfile.txt",
                "[requires]\n# zlib/1.2.11\nfmt/10.1.0#rev\n"
            ),
            ["fmt"]
        );
        assert_eq!(
            found("Makefile", "# LIBS = -lz\nLIBS = -lcurl # -lssl\n"),
            ["curl"]
        );
    }

    #[test]
    fn package_references_in_any_attribute_order() {
        let csproj = "<!-- <PackageReference Include=\"Serilog\" Version=\"1\"/> -->\n<PackageReference Version=\"13\" Include=\"Newtonsoft.Json\"/>\n<PackageReference\n  Include='Dapper'>\n<Version>2</Version></PackageReference>\n<PackageReference Update=\"NUnit\" Version=\"4\"/><Compile Include=\"A.cs\"/><PackageReference Condition=\"$(V) > 6\" Include=\"Polly\"/>";
        assert_eq!(
            names(&parse_manifest("a.csproj", "a.csproj", csproj)),
            ["Newtonsoft.Json", "Dapper", "Polly"]
        );
    }

    #[test]
    fn include_keys_are_specific_first() {
        assert_eq!(include_keys("boost/asio.hpp"), ["boost/asio", "boost"]);
        assert_eq!(include_keys("zlib.h"), ["zlib"]);
        assert_eq!(include_keys("curl/curl.h"), ["curl/curl", "curl"]);
    }

    #[test]
    fn parses_setup_py_and_gemspec() {
        let setup = "base = [\n  'requests>=2',  # not 'this'\n]\nsetup(\n  install_requires=base,\n  extras_require={'fast': ['orjson[x]; python_version>\"3\"'], 'test': ['pytest']},\n  tests_require=['mock'])";
        let hits = parse_manifest("setup.py", "setup.py", setup);
        assert_eq!(names(&hits), ["requests", "orjson", "pytest", "mock"]);
        let dev: Vec<bool> = hits.iter().map(|h| h.dev).collect();
        assert_eq!(dev, [false, false, true, true]);

        let spec = "Gem::Specification.new do |s|\n  s.add_dependency 'rack', '~> 3'\n  s.add_runtime_dependency(\"tilt\")\n  s.add_development_dependency %q<nokogiri>\nend";
        let hits = parse_manifest("x.gemspec", "x.gemspec", spec);
        assert_eq!(names(&hits), ["rack", "tilt", "nokogiri"]);
        assert!(hits[2].dev && !hits[0].dev);
    }

    #[test]
    fn gradle_strings_with_colons_are_not_dependencies() {
        let gradle = "implementation \"junit:junit:4\"\n  testImplementation 'commons-io:commons-io:2'\n  api 'org.slf4j:slf4j-api'\noptions.compilerArgs << \"-Xlint:-serial\"\ndef task = \"connect:runtime\"\nid 'a:b'";
        let hits = parse_manifest("build.gradle", "build.gradle", gradle);
        assert_eq!(names(&hits), ["junit", "commons-io", "slf4j-api"]);
    }

    #[test]
    fn reads_version_catalogs_and_dev_extras() {
        let catalog = "[versions]\nv = \"1\"\n[libraries]\na = { group = \"androidx.room\", name = \"room-ktx\", version.ref = \"v\" }\nb = { module = \"com.squareup.okhttp3:okhttp\" }\nc = \"com.google.guava:guava:33\"\njunit = { group = \"junit\", name = \"junit\" }\n[plugins]\nx = { id = \"a.b\" }";
        let hits = parse_manifest("gradle/libs.versions.toml", "libs.versions.toml", catalog);
        let mut runtime: Vec<_> = hits
            .iter()
            .filter(|h| !h.dev)
            .map(|h| h.name.as_str())
            .collect();
        runtime.sort_unstable();
        assert_eq!(runtime, ["guava", "okhttp", "room-ktx"]);
        assert_eq!(hits.len(), 4);

        let pyproject = "[project]\nname = 'x'\ndependencies = []\n[project.optional-dependencies]\nqt = ['pyside6']\ndev = ['pytest']";
        let hits = parse_manifest("pyproject.toml", "pyproject.toml", pyproject);
        let dev: Vec<_> = hits
            .iter()
            .filter(|h| h.dev)
            .map(|h| h.name.as_str())
            .collect();
        assert_eq!(dev, ["pytest"]);
    }

    #[test]
    fn compiled_requirements_keep_direct_dependencies() {
        let compiled = "# autogenerated by uv\n#    uv pip compile requirements.in -o requirements.txt\ncertifi==1\n    # via requests\nflask==3 \\\n    --hash=sha256:aa\n    # via -r requirements.in\nrequests==2\n    # via\n    #   -r requirements.in\n    #   other\nsix==1\n    # via\n    #   flask\n";
        let hits = parse_manifest("requirements.txt", "requirements.txt", compiled);
        assert_eq!(names(&hits), ["flask", "requests"]);
    }
}
