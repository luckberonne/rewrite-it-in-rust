//! Third-party dependency detection from manifests and imports.

mod jvm;
mod native;
mod packages;
mod python;
#[cfg(test)]
mod tests;

pub use native::include_keys;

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

/// Parse a manifest file into dependency names.
pub fn parse_manifest(rel: &str, file_name: &str, content: &str) -> Vec<DepHit> {
    match file_name {
        "pyproject.toml" | "Pipfile" => python::toml_tables(rel, content),
        "setup.py" => python::setup_py(rel, content),
        f if f.starts_with("requirements") && f.ends_with(".txt") => {
            python::requirements(rel, content)
        }
        "package.json" => packages::npm(rel, content),
        "composer.json" => packages::composer(rel, content),
        "go.mod" => packages::go_mod(rel, content),
        "Gemfile" => packages::gemfile(rel, content),
        "Directory.Packages.props" => packages::nuget(rel, content),
        "pom.xml" => jvm::pom(rel, content),
        "libs.versions.toml" => jvm::version_catalog(rel, content),
        "build.gradle" | "build.gradle.kts" => jvm::gradle(rel, content),
        "vcpkg.json" => native::vcpkg(rel, content),
        "CMakeLists.txt" => native::cmake(rel, content),
        "conanfile.txt" | "conanfile.py" => native::conan(rel, content),
        "meson.build" => native::meson(rel, content),
        "Makefile" | "makefile" | "GNUmakefile" => native::make(rel, content),
        f if f.ends_with(".gemspec") => packages::gemspec(rel, content),
        f if f.ends_with(".csproj") || f.ends_with(".fsproj") => packages::nuget(rel, content),
        _ => Vec::new(),
    }
}
