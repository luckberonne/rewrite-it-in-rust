//! What each manifest format gives.

mod formats;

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
    let setup = "setup(install_requires=['lib @ https://x/lib.zip', 'git+https://x/y.git', 'six'])";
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
    // uv lets the project say which command to name.
    let custom = compiled.replace("uv pip compile requirements.in", "make lock");
    let hits = parse_manifest("requirements.txt", "requirements.txt", &custom);
    assert_eq!(names(&hits), ["flask", "requests"]);
    // `uv export` names the project, so nothing is known to be direct: all stay.
    let export = "# This file was autogenerated by uv via the following command:\n#    uv export\nflask==3\n    # via app\nsix==1\n    # via flask\n";
    let hits = parse_manifest("requirements.txt", "requirements.txt", export);
    assert_eq!(names(&hits), ["flask", "six"]);
}
