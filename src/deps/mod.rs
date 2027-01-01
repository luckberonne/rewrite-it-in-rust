//! Third-party dependency detection from manifests and imports.

mod jvm;
mod native;
mod packages;
mod python;
mod requirements;
#[cfg(test)]
mod tests;

use crate::cratemap::normalize;

pub use native::include_keys;
pub use requirements::Requirements;

/// A dependency name found somewhere in the project.
#[derive(Debug, Clone)]
pub struct DepHit {
    pub ecosystem: &'static str,
    pub name: String,
    /// The Maven group, which tells `core` of this project from everybody else's `core`.
    /// Empty where a name is enough.
    pub group: String,
    pub source: String,
    /// Declared in a manifest (as opposed to guessed from an import/include).
    pub declared: bool,
    /// Development/test/docs-only dependency (devDependencies, dependency groups, test scope…).
    pub dev: bool,
}

impl DepHit {
    /// Something the code uses without any manifest saying so.
    pub fn from_import(ecosystem: &'static str, name: String, source: String) -> DepHit {
        DepHit {
            ecosystem,
            name,
            group: String::new(),
            source,
            declared: false,
            dev: false,
        }
    }
}

/// A package this repository publishes: depending on it is not third-party.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OwnPackage {
    pub ecosystem: &'static str,
    pub name: String,
    pub group: String,
}

impl OwnPackage {
    pub fn is(&self, hit: &DepHit) -> bool {
        self.ecosystem == hit.ecosystem
            && self.group == hit.group
            && (self.name == hit.name || normalize(&self.name) == normalize(&hit.name))
    }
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
        _ if [".csproj", ".fsproj", ".vbproj", ".sln", ".slnx"]
            .iter()
            .any(|e| file_name.ends_with(e)) =>
        {
            ".NET"
        }
        _ if file_name.ends_with(".vcxproj") => "MSBuild (C++)",
        _ if file_name.ends_with(".xcodeproj") => "Xcode",
        _ => return None,
    })
}

/// A file that declares dependencies in a format nothing here reads: to be said, as a project with
/// no dependency found looks the same.
pub fn is_unread_manifest(file_name: &str) -> bool {
    matches!(
        file_name,
        "Package.swift"
            | "mix.exs"
            | "rebar.config"
            | "pubspec.yaml"
            | "cpanfile"
            | "Makefile.PL"
            | "Build.PL"
            | "dist.ini"
            | "build.mill"
            | "build.sc"
            | "build.zig.zon"
    )
}

/// Whether a file is a manifest we know how to read. `rel` is its path in the project.
pub fn is_manifest(rel: &str) -> bool {
    let file_name = rel.rsplit('/').next().unwrap_or(rel);
    matches!(
        file_name,
        "pyproject.toml"
            | "Pipfile"
            | "setup.py"
            | "setup.cfg"
            | "package.json"
            | "go.mod"
            | "pom.xml"
            | "Gemfile"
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
            | "Directory.Build.props"
            | "Directory.Build.targets"
            | "packages.config"
    ) || [
        ".gemspec",
        ".csproj",
        ".fsproj",
        ".vbproj",
        ".versions.toml",
        ".wrap",
    ]
    .iter()
    .any(|e| file_name.ends_with(e))
        || jvm::is_gradle_script(file_name)
        || jvm::is_sbt_file(rel)
        || is_requirements(rel)
}

/// `requirements.txt` and its relatives, which [`Requirements`] reads together.
pub fn is_requirements(rel: &str) -> bool {
    requirements::is_requirements_file(rel)
}

/// A manifest that makes its folder a package or program of another ecosystem than Rust's.
pub fn is_package_manifest(file_name: &str) -> bool {
    matches!(
        file_name,
        "pyproject.toml"
            | "setup.py"
            | "Pipfile"
            | "package.json"
            | "go.mod"
            | "pom.xml"
            | "build.gradle"
            | "build.gradle.kts"
            | "build.sbt"
            | "Gemfile"
            | "composer.json"
            | "Package.swift"
            | "mix.exs"
            | "pubspec.yaml"
    ) || [".gemspec", ".csproj", ".fsproj", ".vbproj"]
        .iter()
        .any(|e| file_name.ends_with(e))
}

fn hit(ecosystem: &'static str, name: &str, source: &str) -> DepHit {
    DepHit {
        declared: true,
        ..DepHit::from_import(ecosystem, name.trim().to_string(), source.to_string())
    }
}

/// Tools to test, check and package that are often declared without a test scope or group.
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
            | "scalatest"
            | "mockk"
            | "pytest"
            | "tox"
            | "nox"
            | "flake8"
            | "pylint"
            | "mypy"
            | "black"
            | "ruff"
            | "isort"
            | "pre-commit"
            | "setuptools"
            | "wheel"
            | "twine"
    )
}

/// The package a manifest publishes, if it names one.
pub fn own_package(file_name: &str, content: &str) -> Option<OwnPackage> {
    let (ecosystem, name) = match file_name {
        "package.json" => ("npm", packages::json_name(content)?),
        "composer.json" => ("php", packages::json_name(content)?),
        "pyproject.toml" => ("python", python::pyproject_name(content)?),
        "setup.cfg" => ("python", python::setup_cfg_name(content)?),
        "go.mod" => ("go", packages::go_module(content)?),
        "pom.xml" => return jvm::pom_package(content),
        f => ("ruby", f.strip_suffix(".gemspec")?.to_string()),
    };
    Some(OwnPackage {
        ecosystem,
        name,
        group: String::new(),
    })
}

/// Requirements files that this manifest reads its dependencies from: their paths in the
/// project, and whether they are for development only.
pub fn requirement_files(rel: &str, file_name: &str, content: &str) -> Vec<(String, bool)> {
    python::requirement_files(rel, file_name, content)
}

/// Parse a manifest file into dependency names.
pub fn parse_manifest(rel: &str, file_name: &str, content: &str) -> Vec<DepHit> {
    match file_name {
        "pyproject.toml" => python::pyproject(rel, content),
        "Pipfile" => python::pipfile(rel, content),
        "setup.py" => python::setup_py(rel, content),
        "setup.cfg" => python::setup_cfg(rel, content),
        "package.json" => packages::npm(rel, content),
        "composer.json" => packages::composer(rel, content),
        "go.mod" => packages::go_mod(rel, content),
        "Gemfile" => packages::gemfile(rel, content),
        "packages.config" => packages::nuget_config(rel, content),
        "pom.xml" => jvm::pom(rel, content),
        "vcpkg.json" => native::vcpkg(rel, content),
        "CMakeLists.txt" => native::cmake(rel, content),
        "conanfile.txt" => native::conan_txt(rel, content),
        "conanfile.py" => native::conan_py(rel, content),
        "meson.build" => native::meson(rel, content),
        "Makefile" | "makefile" | "GNUmakefile" => native::make(rel, content),
        f if f.ends_with(".versions.toml") => jvm::version_catalog(rel, content),
        f if f.ends_with(".gemspec") => packages::gemspec(rel, content),
        f if f.ends_with(".wrap") => native::meson_wrap(rel, f),
        f if f.ends_with("proj") || f.ends_with(".props") || f.ends_with(".targets") => {
            packages::nuget(rel, content)
        }
        f if jvm::is_gradle_script(f) => jvm::gradle(rel, content),
        _ if jvm::is_sbt_file(rel) => jvm::sbt(rel, content),
        _ if is_requirements(rel) => requirements::parse(rel, content),
        _ => Vec::new(),
    }
}
