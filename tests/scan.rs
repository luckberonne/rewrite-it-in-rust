//! End-to-end: what `cargo riir scan` counts, on small projects written for each case.

use serde_json::Value;
use std::path::{Path, PathBuf};
use std::process::Command;

/// A project in a temporary folder, removed when the test ends.
struct Project(PathBuf);

impl Project {
    fn new(name: &str, files: &[(&str, &str)]) -> Project {
        let dir = std::env::temp_dir().join(format!("riir-scan-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let project = Project(dir.join("project"));
        for (rel, content) in files {
            project.write(rel, content.as_bytes());
        }
        project
    }

    fn write(&self, rel: &str, content: &[u8]) {
        let path = self.0.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn run(&self, args: &[&str]) -> String {
        let out = Command::new(env!("CARGO_BIN_EXE_cargo-riir"))
            .args(["riir", "scan"])
            .arg(&self.0)
            .args(args)
            .env("NO_COLOR", "1")
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    }

    fn scan(&self) -> Report {
        Report(serde_json::from_str(&self.run(&["--json"])).unwrap())
    }
}

impl Drop for Project {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(self.0.parent().unwrap_or(Path::new(&self.0)));
    }
}

struct Report(Value);

impl Report {
    /// `runtime | dev`, each sorted: the packages that manifests declare.
    fn deps(&self) -> String {
        let list = |dev: bool| {
            let mut names: Vec<&str> = self.0["dependencies"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|d| d["dev"] == dev && d["declared"] == true)
                .map(|d| d["name"].as_str().unwrap())
                .collect();
            names.sort_unstable();
            names.join(" ")
        };
        format!("{} | {}", list(false), list(true))
    }

    fn units(&self) -> Vec<&str> {
        let mut ids: Vec<&str> = self.0["units"]
            .as_array()
            .unwrap()
            .iter()
            .map(|u| u["id"].as_str().unwrap())
            .collect();
        ids.sort_unstable();
        ids
    }

    /// (files, code, test code) of a language.
    fn lang(&self, name: &str) -> (u64, u64, u64) {
        let n = |l: &Value, key: &str| l[key].as_u64().unwrap();
        self.0["languages"]
            .as_array()
            .unwrap()
            .iter()
            .find(|l| l["language"] == name)
            .map_or((0, 0, 0), |l| {
                (n(l, "files"), n(l, "code"), n(l, "test_code"))
            })
    }
}

#[test]
fn requirements_follow_their_includes() {
    let p = Project::new(
        "includes",
        &[
            ("app.py", "x = 1\n"),
            (
                "requirements.txt",
                "-r requirements/base.txt\n--requirement=requirements/web.txt  # web\n\
                 -r requirements.txt\n-r ../outside.txt\n-r /etc/passwd\n-r missing.txt\n\
                 -r https://example.com/r.txt\n-c constraints.txt\n-e .\n\
                 -e git+https://example.com/x/tool.git#egg=tool\n",
            ),
            ("requirements/base.txt", "flask==3.0.0\n-rextra.txt\n"),
            // A cycle: extra -> base -> extra.
            ("requirements/extra.txt", "six\n-r base.txt\n"),
            ("requirements/web.txt", "gunicorn\n"),
            (
                "requirements-dev.txt",
                "-r requirements.txt\n-r tools/more.txt\n-r requirements/shared.txt\nresponses\n",
            ),
            ("tools/more.txt", "furo\n"),
            // Nothing in its name says that only the development file asks for it.
            ("requirements/shared.txt", "faker\n"),
            ("constraints.txt", "celery==5\n"),
            ("requirements-pins.txt", "urllib3<2\n"),
            (
                "requirements/prod.txt",
                "-c ../requirements-pins.txt\nsentry-sdk\n",
            ),
        ],
    );
    p.write("../outside.txt", b"outsider\n");
    assert_eq!(
        p.scan().deps(),
        "flask gunicorn sentry-sdk six tool | faker furo responses"
    );
}

/// `requirements/` can also hold what the product has to do, in prose.
#[test]
fn a_requirements_folder_is_read_when_it_lists_packages() {
    let p = Project::new(
        "reqdir",
        &[
            ("app.py", "x = 1\n"),
            ("requirements/base.txt", "-c constraints.txt\ndjango==4\n"),
            ("requirements/dev.txt", "-r base.txt\nresponses==8\n"),
            ("requirements/heroku.txt", "-r base.txt\ngunicorn==20\n"),
            ("requirements/constraints.txt", "urllib3<2\n"),
            ("docs/requirements/login.txt", "The user logs in.\n"),
            ("requirements/export.txt", "Reports export to CSV\n"),
        ],
    );
    assert_eq!(p.scan().deps(), "django gunicorn | responses");
}

#[cfg(unix)]
#[test]
fn an_include_does_not_follow_a_link_out_of_the_project() {
    let p = Project::new(
        "links",
        &[
            ("app.py", "x = 1\n"),
            ("requirements.txt", "flask\n-r linked.txt\n"),
        ],
    );
    p.write("../secret.txt", b"secret\n");
    std::os::unix::fs::symlink(p.0.join("../secret.txt"), p.0.join("linked.txt")).unwrap();
    assert_eq!(p.scan().deps(), "flask | ");
}

#[test]
fn setuptools_reads_dependencies_from_files() {
    let p = Project::new(
        "dynamic",
        &[
            ("w/__init__.py", "x = 1\n"),
            (
                "pyproject.toml",
                "[project]\nname = 'w'\ndynamic = ['dependencies', 'optional-dependencies']\n\
                 [tool.setuptools.dynamic]\ndependencies = {file = ['deps/runtime.txt']}\n\
                 [tool.setuptools.dynamic.optional-dependencies]\n\
                 redis = {file = 'requirements-redis.txt'}\ndev = {file = ['requirements-checks.txt']}\n",
            ),
            ("deps/runtime.txt", "Flask==3.1.3\n"),
            ("requirements-redis.txt", "redis\n"),
            ("requirements-checks.txt", "responses\n"),
            (
                "sub/setup.cfg",
                "[options]\ninstall_requires = file: core.txt\n[options.extras_require]\ntest = file: t.txt\n",
            ),
            ("sub/core.txt", "click\n"),
            ("sub/t.txt", "faker\n"),
        ],
    );
    assert_eq!(p.scan().deps(), "Flask click redis | faker responses");
}

#[test]
fn modules_of_the_repository_are_not_dependencies() {
    let pom = |body: &str| {
        format!(
            "<project><parent><groupId>com.acme</groupId><artifactId>parent</artifactId></parent>{body}</project>"
        )
    };
    let p = Project::new(
        "own",
        &[
            ("java/core/pom.xml", &pom("<artifactId>core</artifactId>")),
            (
                "java/app/pom.xml",
                &pom(
                    "<artifactId>app</artifactId><dependencies><dependency><groupId>com.acme</groupId><artifactId>core</artifactId></dependency><dependency><groupId>org.slf4j</groupId><artifactId>slf4j-api</artifactId></dependency></dependencies>",
                ),
            ),
            (
                "go/go.mod",
                "module example.com/app\nrequire (\n\texample.com/app/api v0.0.0\n\tgithub.com/spf13/cobra v1.8.0\n\tgolang.org/x/tools v0.1.0\n)\ntool golang.org/x/tools/cmd/stringer\n",
            ),
            ("go/api/go.mod", "module example.com/app/api\n"),
            (
                "go/main.go",
                "package main\n\nimport \"golang.org/x/tools/go/ast\"\n\nfunc main() {}\n",
            ),
        ],
    );
    assert_eq!(
        p.scan().deps(),
        "github.com/spf13/cobra golang.org/x/tools slf4j-api | "
    );
}

#[test]
fn the_rust_side_of_a_port_is_not_work_to_do() {
    let p = Project::new(
        "port",
        &[
            ("src/a.py", "def f():\n    return 1\n"),
            ("tests/test_a.py", "x = 1\n"),
            ("rust/app/Cargo.toml", "[package]\n"),
            ("rust/app/src/main.rs", "fn main() {}\n"),
            ("rust/app/tests/parity.py", "x = 1\n"),
            ("rust/app/include/app.h", "int f(void);\n"),
            ("rust/inputs/gen.py", "import json\nprint(1)\n"),
            ("rust/requirements.txt", "numpy\n"),
            ("rust/build", "#!/bin/sh\ncargo build\n"),
        ],
    );
    let r = p.scan();
    assert_eq!(r.units(), ["src/a"]);
    assert_eq!(r.lang("Python"), (2, 2, 1));
    assert_eq!(r.lang("Rust"), (1, 1, 0));
    assert_eq!(r.lang("C"), (0, 0, 0));
    assert_eq!(r.deps(), " | numpy");
    assert_eq!(r.0["rust_side"]["files"], 4);
    assert_eq!(
        r.0["rust_side"]["dirs"],
        serde_json::json!(["rust", "rust/app"])
    );
    let text = p.run(&[]);
    assert!(
        text.contains("4 file(s) in rust/, rust/app/ only serve the Rust code there"),
        "{text}"
    );
    let all: Value = serde_json::from_str(&p.run(&["--json", "--all-dirs"])).unwrap();
    assert_eq!(all["rust_side"]["files"], 0);
    assert_eq!(all["files"], 7);
}

#[test]
fn legacy_code_and_bindings_next_to_a_crate_still_count() {
    let p = Project::new(
        "mixed",
        &[
            // The root holds the port and what it replaces.
            ("Cargo.toml", "[package]\n"),
            ("src/lib.rs", "pub fn a() {}\n"),
            ("src/a.c", "int a(void) { return 1; }\n"),
            ("scripts/gen.py", "x = 1\n"),
            // A module half ported: its tests are the oracle.
            ("lib/parser/Cargo.toml", "[package]\n"),
            ("lib/parser/src/lib.rs", "pub fn p() {}\n"),
            ("lib/parser/parser.c", "int p(void) { return 1; }\n"),
            ("lib/parser/tests/test_p.c", "int t;\n"),
            // Bindings have a manifest of their own, wherever they are.
            ("rust/Cargo.toml", "[workspace]\n"),
            ("rust/py/Cargo.toml", "[package]\n"),
            ("rust/py/pyproject.toml", "[project]\nname = 'b'\n"),
            ("rust/py/python/b.py", "x = 1\n"),
            ("rust/py/tests/test_b.py", "x = 1\n"),
            // Without one, `__init__.py` still says that somebody imports it.
            ("crates/wrap/Cargo.toml", "[package]\n"),
            ("crates/wrap/wrap/__init__.py", "x = 1\n"),
            // The original, kept inside the port to compare with it.
            ("app-rs/Cargo.toml", "[package]\n"),
            ("app-rs/legacy/app.rb", "puts 1\n"),
            // Not named after Rust: a script next to the crate may be what it replaces.
            ("jobs/Cargo.toml", "[package]\n"),
            ("jobs/nightly.sh", "echo 1\n"),
        ],
    );
    let r = p.scan();
    assert_eq!(r.0["rust_side"]["files"], 0, "{}", r.0["rust_side"]);
    assert_eq!(r.lang("C"), (3, 2, 1));
    assert_eq!(r.lang("Python"), (4, 3, 1));
    assert_eq!(r.lang("Ruby"), (1, 1, 0));
    assert_eq!(r.lang("Shell"), (1, 1, 0));
}

#[test]
fn scripts_without_extension_are_seen() {
    let p = Project::new(
        "shebang",
        &[
            (
                "bin/report",
                "#!/usr/bin/env python3\nimport lib\nprint(1)\n",
            ),
            // Two programs: nothing can import the one without extension.
            ("bin/tool", "#!/usr/bin/env -S python3.12 -u\nprint(1)\n"),
            ("bin/tool.py", "print(2)\n"),
            ("bin/uses.py", "import tool\n"),
            ("deploy", "#!/bin/bash\n# comment\necho hi\n"),
            ("LICENSE", "#1 rule: be nice\n"),
            ("notes", "no first line to speak of"),
            ("Makefile", "#!/usr/bin/make -f\nall:\n"),
            // Copied by Gradle, written by Autoconf, and Tcl that starts as a shell script.
            ("gradlew", "#!/bin/sh\nexec java\n"),
            (
                "configure",
                "#! /bin/sh\n# Guess values.\n# Generated by GNU Autoconf 2.71 for x.\necho\n",
            ),
            (
                "viewer",
                "#!/bin/sh\n# Tcl ignores the next line \\\nexec wish \"$0\" -- \"$@\"\nputs hi\n",
            ),
        ],
    );
    p.write("blob", b"#!/bin/sh\n\0\x01\x02");
    p.write("empty", b"");
    let r = p.scan();
    assert_eq!(
        r.units(),
        ["bin/report", "bin/tool", "bin/tool.py", "bin/uses"]
    );
    assert_eq!(r.lang("Shell"), (1, 1, 0));
    assert_eq!(r.0["generated_files"], 2);
    let uses = r.0["units"]
        .as_array()
        .unwrap()
        .iter()
        .find(|u| u["id"] == "bin/uses")
        .unwrap();
    assert_eq!(uses["depends_on"], serde_json::json!(["bin/tool.py"]));
}
