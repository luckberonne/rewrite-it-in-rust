//! What each manifest format has that is easy to get wrong.

use super::super::*;

/// `runtime | dev`, each sorted.
fn deps(rel: &str, content: &str) -> String {
    let file = rel.rsplit('/').next().unwrap();
    assert!(is_manifest(rel), "{rel}");
    let hits = parse_manifest(rel, file, content);
    let list = |dev: bool| {
        let mut names: Vec<&str> = hits
            .iter()
            .filter(|h| h.dev == dev && h.declared)
            .map(|h| h.name.as_str())
            .collect();
        names.sort_unstable();
        names.join(" ")
    };
    format!("{} | {}", list(false), list(true))
}

#[test]
fn gradle_constraints_and_platforms_pin_versions() {
    let gradle = r#"
buildscript {
  dependencies { classpath "com.android.tools.build:gradle:8.0" }
}
dependencyManagement {
  imports { mavenBom "org.springframework.cloud:spring-cloud-dependencies:2023" }
  dependencies { dependency "org.apache.commons:commons-text:1.11" }
}
configurations.all { resolutionStrategy { force "org.ow2.asm:asm:9" } }
dependencies {
  constraints {
    implementation("com.google.guava:guava:33.0.0-jre") { because "a { b" }
    api "org.yaml:snakeyaml:2.0"
  }
  implementation platform("com.fasterxml.jackson:jackson-bom:2.17.0")
  implementation(enforcedPlatform('io.netty:netty-parent:4.1'))
  implementation "org.slf4j:slf4j-api:2.0.0"
  implementation group: 'com.squareup.okio', name: 'okio', version: '3'
  implementation(
    "io.ktor:ktor-client-core:2.3"
  )
  testImplementation(
    "org.testcontainers:postgresql:1.19"
  )
  integrationTestImplementation "org.testcontainers:kafka:1.19"
  api("com.squareup.moshi:moshi") { exclude group: 'org.jetbrains', module: 'annotations' }
  implementation "db.local:5432"
}
"#;
    assert_eq!(
        deps("app/build.gradle", gradle),
        "ktor-client-core moshi okio slf4j-api | gradle kafka postgresql"
    );
    let multiplatform = r#"kotlin { sourceSets {
  val commonMain by getting { dependencies { implementation("io.ktor:ktor-client-core:2") } }
  val commonTest by getting { dependencies { implementation("app.cash.turbine:turbine:1") } }
} }"#;
    assert_eq!(
        deps("build.gradle.kts", multiplatform),
        "ktor-client-core | turbine"
    );
    assert!(is_manifest("gradle/dependencies.gradle"));
    assert!(!is_manifest("settings.gradle.kts"));
}

#[test]
fn version_catalogs_skip_boms() {
    let catalog = "[libraries]\nbom = { module = \"com.squareup.okhttp3:okhttp-bom\", version = \"4\" }\ncore = { module = \"com.squareup.okhttp3:okhttp\" }\nboot = \"org.springframework.boot:spring-boot-dependencies:3\"\n[bundles]\nnet = [\"core\"]\n";
    assert_eq!(deps("gradle/libs.versions.toml", catalog), "okhttp | ");
}

#[test]
fn sbt_reads_modules_and_leaves_plugins_and_overrides() {
    let sbt = r#"// "org.old" %% "commented" % "1"
lazy val root = (project in file(".")).settings(
  libraryDependencies ++= Seq(
    "org.typelevel" %% "cats-core" % catsVersion,
    "org.scala-js" %%% "scalajs-dom" % "2.8", "org.scalameta" %% "munit" % "1" % Test,
    "org.scalatest" %% "scalatest" % "3.2" % "test,it"
  ),
  dependencyOverrides ++= Seq(
    "com.google.guava" % "guava" % "33"
  ),
  libraryDependencies += "org.postgresql" % "postgresql" % "42.7"
)
addCompilerPlugin("org.typelevel" %% "kind-projector" % "0.13")
"#;
    assert_eq!(
        deps("build.sbt", sbt),
        "cats-core postgresql scalajs-dom | munit scalatest"
    );
    assert!(is_manifest("project/Dependencies.scala"));
    assert!(!is_manifest("project/plugins.sbt"));
    assert!(!is_manifest("src/Dependencies.scala"));
}

#[test]
fn maven_knows_its_own_modules_by_group() {
    let app = "<project><parent><groupId>com.acme</groupId><artifactId>parent</artifactId></parent><artifactId>app</artifactId><dependencies>\
<dependency><groupId>${project.groupId}</groupId><artifactId>core</artifactId></dependency>\
<dependency><groupId>com.google.zxing</groupId><exclusions><exclusion><artifactId>x</artifactId></exclusion></exclusions><artifactId>core</artifactId></dependency></dependencies></project>";
    let core = "<project><parent><groupId>com.acme</groupId><artifactId>parent</artifactId></parent><artifactId>core</artifactId></project>";
    let own = own_package("pom.xml", core).unwrap();
    let hits = parse_manifest("app/pom.xml", "pom.xml", app);
    let third_party: Vec<&str> = hits
        .iter()
        .filter(|h| !own.is(h))
        .map(|h| h.group.as_str())
        .collect();
    assert_eq!(hits.len(), 2);
    assert_eq!(third_party, ["com.google.zxing"]);
    assert_eq!(own_package("pom.xml", app).unwrap().name, "app");
}

#[test]
fn go_mod_directives() {
    let gomod = "module \"example.com/app\"\n\ntoolchain go1.24.1\n\ntool (\n\tgolang.org/x/tools/cmd/stringer\n)\ntool github.com/golangci/golangci-lint/cmd/golangci-lint\n\nrequire (\n\t// api\n\texample.com/app/api v0.0.0\n\tgithub.com/spf13/cobra v1.8.0\n\tgithub.com/golangci/golangci-lint v1.60.0\n\tgolang.org/x/sync v0.1.0 // indirect\n)\n\nreplace (\n\texample.com/app/api => ./api\n\tgithub.com/spf13/cobra => github.com/me/cobra v1.8.1\n)\nreplace example.com/shared => ../shared\nrequire example.com/shared v1.0.0\nexclude (\n\tgithub.com/old/thing v1.0.0\n)\n";
    assert_eq!(
        deps("go.mod", gomod),
        "github.com/spf13/cobra | github.com/golangci/golangci-lint"
    );
    assert_eq!(
        own_package("go.mod", gomod).unwrap().name,
        "example.com/app"
    );
}

#[test]
fn npm_skips_the_workspace_and_resolves_aliases() {
    let package = r#"{"dependencies":{"@me/b":"workspace:*","local":"file:../lib","old":"npm:lodash@4","scoped":"npm:@a/b@1","zod":"catalog:"},
"devDependencies":{"jest":"^29"}}"#;
    assert_eq!(deps("package.json", package), "@a/b lodash zod | jest");
}

#[test]
fn composer_platform_requirements_are_not_packages() {
    let composer = r#"{"name":"acme/app","require":{"php":">=8","php-64bit":"*","ext-json":"*","lib-icu":"*","composer-runtime-api":"^2","monolog/monolog":"^3"},"require-dev":{"phpunit/phpunit":"^10"}}"#;
    assert_eq!(
        deps("composer.json", composer),
        "monolog/monolog | phpunit/phpunit"
    );
}

#[test]
fn nuget_central_versions_and_private_assets() {
    let central = r#"<Project><ItemGroup><PackageVersion Include="xunit" Version="2"/>
<GlobalPackageReference Include="Nerdbank.GitVersioning" Version="3"/></ItemGroup></Project>"#;
    assert_eq!(
        deps("Directory.Packages.props", central),
        " | Nerdbank.GitVersioning"
    );
    let app = r#"<PackageReference Include="Serilog"/><PackageReference Include="MinVer"><PrivateAssets>all</PrivateAssets></PackageReference>
<PackageReference PrivateAssets="All" Include="StyleCop.Analyzers" /><PackageReference Include="Dapper"><Version>2</Version></PackageReference>"#;
    assert_eq!(
        deps("src/App.csproj", app),
        "Dapper Serilog | MinVer StyleCop.Analyzers"
    );
    let specs = r#"<PackageReference Include="Microsoft.NET.Test.Sdk"/><PackageReference Include="Shouldly"/>"#;
    assert_eq!(
        deps("specs/Specs.csproj", specs),
        " | Microsoft.NET.Test.Sdk Shouldly"
    );
    let old = r#"<packages><package id="Newtonsoft.Json" version="12"/><package id="NUnit.Runners" developmentDependency="true"/></packages>"#;
    assert_eq!(
        deps("old/packages.config", old),
        "Newtonsoft.Json | NUnit.Runners"
    );
}

#[test]
fn gemfile_blocks_nest() {
    let gemfile = "group :test do\n  platforms :mri do\n    gem \"byebug\"\n  end\n  gem \"webmock\"\nend\ngroup(:development) { gem \"pry\" }\ngroup :style, :tests, optional: true do\n  gem 'yard'\nend\nif RUBY_VERSION > \"3\"\n  gem \"base64\"\nend\ngem \"rack\" # end\ngem \"mine\", path: \"./mine\"\ngem \"listen\", groups: [:development, :test]\ngem \"simplecov\", :group => :test\ngem(\"puma\")\n";
    assert_eq!(
        deps("Gemfile", gemfile),
        "base64 puma rack | byebug listen pry simplecov webmock yard"
    );
}

#[test]
fn cmake_downloads_and_pkg_config_modules() {
    let cmake = r#"FetchContent_Declare(
  fmt
  GIT_REPOSITORY https://github.com/fmtlib/fmt.git
  GIT_TAG 10.2.1
)
FetchContent_Declare(googletest URL https://github.com/google/googletest/archive/v1.14.zip)
FetchContent_Declare(local SOURCE_DIR ${CMAKE_SOURCE_DIR}/local)
FetchContent_Declare(mine URL https://example.com/files/mine-1.0.tar.gz)
CPMAddPackage("gh:nlohmann/json@3.11.3")
CPMAddPackage(NAME spdlog GITHUB_REPOSITORY gabime/spdlog VERSION 1.13)
ExternalProject_Add(zstd_ep GIT_REPOSITORY git@github.com:facebook/zstd.git)
ExternalProject_Add(download_data URL ${DATA_URL})
find_package(GTest)
find_package(Threads)
pkg_check_modules(DEPS REQUIRED IMPORTED_TARGET "glib-2.0 >= 2.50" libcurl>=7 ${EXTRA})
pkg_check_modules(Z QUIET zlib >= 1.2)
"#;
    assert_eq!(
        deps("CMakeLists.txt", cmake),
        "fmt glib-2.0 json libcurl mine spdlog zlib zstd | GTest googletest"
    );
}

#[test]
fn vcpkg_features_and_host_tools() {
    let vcpkg = r#"{"name":"mylib","dependencies":["fmt",{"name":"vcpkg-cmake","host":true},{"name":"mylib","default-features":false}],
"features":{"tls":{"dependencies":["openssl"]},"tests":{"dependencies":["catch2"]}}}"#;
    assert_eq!(
        deps("vcpkg.json", vcpkg),
        "fmt openssl | catch2 vcpkg-cmake"
    );
}

#[test]
fn conan_sections_ranges_and_urls() {
    let text = "[requires]\nzlib/[>=1.2.11 <2]\nasio/cci.20230101\n[tool_requires]\ncmake/3.22\n[test_requires]\ngtest/1.14\n[generators]\nCMakeDeps\n";
    assert_eq!(deps("conanfile.txt", text), "asio zlib | cmake gtest");
    let python = "class P:\n    url = \"https://example.com/download/1.0\"\n    requires = \"openssl/3.2\", \"boost/[>1.80]\"\n    def f(self):\n        self.requires(\"sqlite3/3.45\")\n        self.test_requires('catch2/3.5')\n";
    assert_eq!(
        deps("conanfile.py", python),
        "boost openssl sqlite3 | catch2"
    );
}

#[test]
fn meson_leaves_wraps_and_find_library_as_guesses() {
    let meson = "z = dependency('zlib', fallback: ['zlib', 'zlib_dep'])\nthreads = dependency('threads')\ngtest = dependency('gtest', required: false)\nm = cc.find_library('expat')\n";
    assert_eq!(deps("meson.build", meson), "zlib | gtest");
    let hits = parse_manifest("meson.build", "meson.build", meson);
    assert!(hits.iter().any(|h| h.name == "expat" && !h.declared));
    let wrap = parse_manifest("subprojects/inih.wrap", "inih.wrap", "[wrap-git]\n");
    assert!(wrap.iter().all(|h| h.name == "inih" && !h.declared));
}

#[test]
fn python_tables() {
    let poetry = "[tool.poetry]\nname = 'my-app'\n[tool.poetry.dependencies]\npython = '^3.11'\nclick = '^8'\nmy-lib = {path = '../my-lib', develop = true}\nvendored = {path = 'w/vendored-1.whl'}\n[tool.poetry.group.docs.dependencies]\nmkdocs = '*'\n[tool.poetry.dev-dependencies]\nresponses = '*'\n";
    assert_eq!(
        deps("pyproject.toml", poetry),
        "click vendored | mkdocs responses"
    );
    assert_eq!(
        own_package("pyproject.toml", poetry).unwrap().name,
        "my-app"
    );
    let uv = "[project]\nname = 'a'\ndependencies = ['bird_feeder', 'tqdm>=4']\n[dependency-groups]\ndev = ['httpretty', {include-group = 'lint'}]\n[tool.uv]\ndev-dependencies = ['mypy']\n[tool.uv.sources]\nbird-feeder = {workspace = true}\n";
    assert_eq!(deps("pyproject.toml", uv), "tqdm | httpretty mypy");
    let pipfile = "[[source]]\nname = 'pypi'\n[packages]\nrequests = '*'\n'e1839a8' = {path = '.', editable = true}\n[dev-packages]\nresponses = '*'\n[docs]\nmkdocs = '*'\n[requires]\npython_version = '3.12'\n[scripts]\nstart = 'python app.py'\n";
    assert_eq!(deps("Pipfile", pipfile), "requests | mkdocs responses");
}

#[test]
fn setup_cfg_lists() {
    let cfg = "[metadata]\nname = my_tool\n\n[options]\npackages = find:\ninstall_requires =\n    requests>=2\n    importlib-metadata; python_version<'3.8'\n    # comment\ntests_require = mock\n\n[options.extras_require]\nfast = orjson; ujson\none = six; python_version<'3'\ndocs =\n    furo\n\n[flake8]\nignore =\n    E501\n";
    assert_eq!(
        deps("setup.cfg", cfg),
        "importlib-metadata orjson requests six ujson | furo mock"
    );
    assert_eq!(own_package("setup.cfg", cfg).unwrap().name, "my_tool");
    // Most of these files only configure linters.
    assert_eq!(
        deps("setup.cfg", "[flake8]\nmax-line-length = 100\n"),
        " | "
    );
}

#[test]
fn what_the_build_runs_is_a_development_dependency() {
    let catalog = "[libraries]\nkotlin = { module = \"org.jetbrains.kotlin:kotlin-gradle-plugin\", version = \"2\" }\njmh = \"org.openjdk.jmh:jmh-core:1.37\"\nokio = \"com.squareup.okio:okio:3\"\n";
    assert_eq!(
        deps("gradle/libs.versions.toml", catalog),
        "okio | jmh-core kotlin-gradle-plugin"
    );
}

#[test]
fn hatch_hooks_declare_dependencies() {
    let hook = "[project]\nname = 'a'\ndynamic = ['dependencies']\n[tool.hatch.metadata.hooks.uv-dynamic-versioning]\ndependencies = ['pydantic>=2']\n[tool.hatch.metadata.hooks.uv-dynamic-versioning.optional-dependencies]\ntest = ['pytest']\ncli = ['rich']\n";
    assert_eq!(deps("pyproject.toml", hook), "pydantic rich | pytest");
}

#[test]
fn unread_manifests_are_known() {
    assert!(is_unread_manifest("Package.swift"));
    assert!(is_unread_manifest("mix.exs"));
    assert!(!is_unread_manifest("package.json"));
}
