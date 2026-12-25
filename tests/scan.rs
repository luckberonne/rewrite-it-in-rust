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

/// A language this tool does not know must not make a project look untested.
#[test]
fn unknown_languages_are_named() {
    let vim = "let g:x = 1\n".repeat(40);
    let tcl = "set testdir [file dirname $argv0]\ndo_test 1 { set y 1 }\n";
    let p = Project::new(
        "unknown",
        &[
            ("a.c", "int a(void) { return 1; }\n"),
            ("b.vim", &vim),
            ("tests/a.tcl", "# comment\nset x 1\nputs $x\n"),
            ("checks/b.test", tcl),
            ("checks/c.test", "statement ok\nCREATE TABLE t(a);\n"),
            ("README.md", &"words ".repeat(500)),
            ("types.d.ts", &"declare const x: 1;\n".repeat(50)),
            ("lib.min.js", &"x();".repeat(500)),
        ],
    );
    p.write("tiles.map2", &[0u8; 5000]);
    let r = p.scan();
    assert_eq!(r.lang("Tcl"), (2, 0, 4));
    let named: Vec<(&str, u64)> = r.0["not_counted"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| {
            let extension = n["extension"].as_str().unwrap();
            (extension, n["files"].as_u64().unwrap())
        })
        .collect();
    assert_eq!(named, [("vim", 1), ("test", 1)]);
    let text = p.run(&[]);
    assert!(
        text.contains("Not counted, language unknown: 1 .vim file (1 kB), 1 .test file (1 kB)"),
        "{text}"
    );
}

#[test]
fn an_extension_with_a_tiny_share_is_not_worth_a_line() {
    let c = "int a(void) { return 1; }\n".repeat(400);
    let p = Project::new("share", &[("a.c", &c), ("b.vim", "let x = 1\n")]);
    assert_eq!(p.scan().0["not_counted"], serde_json::json!([]));
}

/// A whole library in one file is still a library.
#[test]
fn large_files_count_and_skipped_ones_are_named() {
    let line = "int f(int a) { return a + 1; } /* padding padding */\n";
    let p = Project::new("large", &[("lib.c", &line.repeat(40_000))]);
    let r = p.scan();
    assert_eq!(r.lang("C"), (1, 40_000, 0));
    assert_eq!(
        r.0["large_files"],
        serde_json::json!([{ "file": "lib.c", "code": 40_000 }])
    );

    let p = Project::new("skipped", &[]);
    p.write("utf16.cs", b"\xff\xfec\0l\0a\0s\0s\0");
    // Sparse: 65 MB that take no space.
    let huge = std::fs::File::create(p.0.join("huge.c")).unwrap();
    huge.set_len(65_000_000).unwrap();
    let text = p.run(&[]);
    assert!(!text.contains("No source files here"), "{text}");
    assert!(text.contains("2 source file(s) skipped"), "{text}");
    let r = p.scan();
    let mut skipped: Vec<(&str, &str)> = r.0["skipped"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| (s["file"].as_str().unwrap(), s["reason"].as_str().unwrap()))
        .collect();
    skipped.sort_unstable();
    assert_eq!(
        skipped,
        [
            ("huge.c", "larger than 64 MB"),
            ("utf16.cs", "not text, or text in UTF-16")
        ]
    );
}

#[test]
fn code_written_by_tools_is_left_out_with_its_grammar() {
    let licence = "// Licence line\n".repeat(30);
    let go = format!(
        "//go:build !x\n\n{licence}\n// Code generated by deepcopy-gen. DO NOT EDIT.\n\npackage x\n"
    );
    let block = format!(
        "/*\n{}*/\n/* This file was automatically generated by SWIG.\n */\nint s;\n",
        "Copyright, without stars\n".repeat(30)
    );
    // The marker is about something else, or comes after the code has started.
    let prose = format!(
        "{licence}// Numbers that are automatically generated by the server.\n\npackage x\n\nvar a = 1\n"
    );
    let later = format!(
        "#include <x.h>\n{}/* Generated by mk. Do not edit this table. */\nint t;\n",
        "int a;\n".repeat(20)
    );
    let p = Project::new(
        "written",
        &[
            ("zz.go", &go),
            ("swig.c", &block),
            (
                "src/parser.tab.c",
                "/* A Bison parser, made by GNU Bison 3.8.2.  */\nint p;\n",
            ),
            ("src/parser.y", "%%\n"),
            (
                "src/lexer.c",
                "#line 1 \"src/lexer.c\"\n\n#define  YY_INT_ALIGNED short int\n\n/* A lexical scanner generated by flex */\nint l;\n",
            ),
            ("src/lexer.l", "%%\n"),
            ("src/other.l", "%%\n"),
            (
                "stem.js",
                "// Generated from arabic.sbl by Snowball 3.1.0 - https://snowballstem.org/\nexport {}\n",
            ),
            ("hand.go", &prose),
            ("table.c", &later),
        ],
    );
    let r = p.scan();
    assert_eq!(r.units(), ["./*.go", "table"]);
    assert_eq!(r.0["generated_files"], 5);
    assert_eq!(
        r.0["generated_from"],
        serde_json::json!(["src/lexer.l", "src/parser.y"])
    );
    assert!(
        p.run(&[])
            .contains("port src/lexer.l, src/parser.y instead"),
        "{}",
        p.run(&[])
    );
}

#[test]
fn a_project_of_generated_code_is_not_called_empty() {
    let p = Project::new(
        "only",
        &[("a.go", "// Code generated by x. DO NOT EDIT.\n")],
    );
    let text = p.run(&[]);
    assert!(!text.contains("No source files here"), "{text}");
    assert!(text.contains("1 generated files left out"), "{text}");
}

#[test]
fn amalgamations_and_bundles_are_left_out_and_named() {
    let body = "int x;\n".repeat(400);
    let sqlite = format!("/*\n** This file is an amalgamation of many C source files.\n*/\n{body}");
    let bundle = format!(
        "var v = (e, n) => () => (n || e((n = {{ exports: {{}} }}).exports, n), n.exports);\n{}",
        "v();\n".repeat(400)
    );
    // `main.c` is as large and written by hand: it counts.
    let project = Project::new(
        "vendored",
        &[
            ("sqlite3.c", &sqlite),
            ("app.node.js", &bundle),
            ("main.c", &body),
        ],
    );

    let report = project.scan().0;
    assert_eq!(report["total_code"], 400);
    assert_eq!(report["files"], 1);
    let left: Vec<&str> = report["left_out"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["file"].as_str().unwrap())
        .collect();
    assert_eq!(left, ["app.node.js", "sqlite3.c"]);
    let text = project.run(&[]);
    assert!(
        text.contains("sqlite3.c left out, 400 lines: many sources"),
        "{text}"
    );
    let all = Report(serde_json::from_str(&project.run(&["--json", "--all-dirs"])).unwrap());
    assert_eq!(all.0["total_code"], 1201);
}

#[test]
fn a_small_web_front_end_in_a_sub_package_is_not_a_gui_project() {
    let core = "int x;\n".repeat(2000);
    let project = Project::new(
        "gui-corner",
        &[
            ("core.c", &core),
            (
                "packages/overlay/package.json",
                r#"{"name": "overlay", "dependencies": {"preact": "10"}}"#,
            ),
            ("packages/overlay/index.js", "run();\n"),
        ],
    );
    let cons = || project.scan().0["verdict"]["cons"].to_string();
    let penalty = "GUI/frontend code detected";

    let small = cons();
    assert!(small.contains("small part of the source"), "{small}");
    assert!(!small.contains(penalty), "{small}");

    // The same front end, now a real part of the source.
    project.write(
        "packages/overlay/index.js",
        "run();\n".repeat(1000).as_bytes(),
    );
    assert!(cons().contains(penalty));

    // Fixtures and examples are no more the product than they are its GUI: they do not make
    // the front end smaller.
    project.write(
        "packages/overlay/index.js",
        "run();\n".repeat(200).as_bytes(),
    );
    project.write("fixtures/big.c", "int y;\n".repeat(20000).as_bytes());
    assert!(cons().contains(penalty), "{}", cons());

    // Desktop UI files have no size to weigh, so they count together with the web ones.
    project.write("packages/overlay/index.js", b"run();\n");
    for name in ["a.xaml", "b.xaml", "c.xaml", "d.xaml"] {
        project.write(name, b"<Window/>\n");
    }
    project.write("packages/overlay/view.jsx", b"run();\n");
    assert!(cons().contains(penalty), "{}", cons());

    // And one that the root package declares, however small.
    project.write("packages/overlay/index.js", b"run();\n");
    project.write("package.json", br#"{"dependencies": {"preact": "10"}}"#);
    assert!(cons().contains(penalty));
}

/// What judges the port is no work to do, and no unit is there twice.
#[test]
fn what_the_contract_names_is_not_work_to_do() {
    let tool = "import sys\n\ndef main():\n    print(open(sys.argv[1]).read())\n\nmain()\n";
    let p = Project::new(
        "contract",
        &[
            ("app/tool.py", tool),
            ("app/extra.py", "def extra():\n    return 1\n"),
            ("legacy/tool.py", tool),
            (
                "tools/drive.py",
                "import subprocess\nsubprocess.run(['x'])\n",
            ),
            ("tools/make_cases.py", "print('case')\n"),
            ("corpus/a.py", "x = 1\n"),
            (
                "riir.toml",
                "[diff]\nold = 'python3 tools/drive.py legacy/tool.py {}'\nnew = 'target/release/tool {}'\ninputs = ['corpus']\n[diff.fuzz]\ngenerator = 'python3 tools/make_cases.py'\n[gate]\noriginal = 'legacy'\n",
            ),
        ],
    );
    let report = p.scan();
    let mut units = report.units();
    units.sort_unstable();
    assert_eq!(units, ["app/extra", "app/tool"]);
    let shown = p.run(&[]);
    assert!(shown.contains("riir.toml"), "it says why: {shown}");
    // Without the live copy, the frozen one is what there is to port.
    std::fs::remove_dir_all(p.0.join("app")).unwrap();
    assert_eq!(p.scan().units(), ["legacy/tool"]);
}

/// In doubt a file counts: a unit that is missing is not seen by anybody.
#[test]
fn the_contract_does_not_hide_work_to_do() {
    let tool = "import sys\n\ndef main():\n    print(open(sys.argv[1]).read())\n\nmain()\n";
    let contract = |old: &str, inputs: &str, original: &str| {
        format!(
            "[diff]\nold = '{old}'\nnew = 'target/release/tool {{}}'\ninputs = ['{inputs}']\n[gate]\noriginal = '{original}'\n"
        )
    };
    // An empty file and a test are the same everywhere: they are no live copy.
    let test = "from tool import main\n\ndef test_main():\n    assert main() is None\n";
    let toml = contract("python3 legacy/tool.py {}", "corpus", "legacy");
    let p = Project::new(
        "contract-trivial",
        &[
            ("legacy/__init__.py", ""),
            ("legacy/tool.py", tool),
            ("legacy/tests/test_tool.py", test),
            ("web/__init__.py", ""),
            ("web/tests/test_tool.py", test),
            ("web/view.py", "def view():\n    return 1\n"),
            ("corpus/a.txt", "x\n"),
            ("riir.toml", &toml),
        ],
    );
    assert!(
        p.scan().units().contains(&"legacy/tool"),
        "{:?}",
        p.scan().units()
    );
    // The program is tried on its own source, and that is the live copy.
    let toml = contract("python3 legacy/tool.py {}", "src", "legacy");
    let p = Project::new(
        "contract-own-source",
        &[
            ("legacy/tool.py", tool),
            ("legacy/more.py", "def more():\n    return 2\n"),
            ("src/tool.py", tool),
            ("src/more.py", "def more():\n    return 2\n"),
            ("riir.toml", &toml),
        ],
    );
    let report = p.scan();
    let mut units = report.units();
    units.sort_unstable();
    assert_eq!(units, ["src/more", "src/tool"]);
    // `original` is a part of the program, and `old` runs the rest of it.
    let toml = contract("python3 app.py {}", "corpus", "pkg");
    let p = Project::new(
        "contract-part",
        &[
            ("app.py", "from pkg.tool import main\n\nmain()\n"),
            ("pkg/__init__.py", ""),
            ("pkg/tool.py", tool),
            ("corpus/a.txt", "x\n"),
            ("riir.toml", &toml),
        ],
    );
    let report = p.scan();
    let units = report.units();
    assert!(
        units.contains(&"app") && units.contains(&"pkg/tool"),
        "{units:?}"
    );
}

#[test]
fn tools_that_the_contract_does_not_run_as_the_program_are_left_out_and_named() {
    let code = "def f(a):\n    return a\n";
    let contract = "[diff]\nold = \"python3 -m app {}\"\nnew = \"true {}\"\ninputs = [\"cases\"]\n";
    let files = [
        ("riir.toml", contract),
        ("app/__init__.py", code),
        (
            "app/__main__.py",
            "from app import core\n# the best tools.\n",
        ),
        ("app/core.py", code),
        ("tools/release.py", code),
        ("generators/make.py", code),
        ("cases/a", "a\n"),
    ];
    let project = Project::new("tool-folders", &files);
    let report = project.scan().0;
    let left: Vec<&str> = report["left_out"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["file"].as_str().unwrap())
        .collect();
    assert_eq!(left, ["generators/make.py", "tools/release.py"]);
    assert!(
        project.run(&[]).contains("tools/release.py left out"),
        "listed, never hidden"
    );

    // What the program names is part of it.
    project.write("app/core.py", b"from tools import release\n");
    let report = project.scan().0;
    let left = report["left_out"].to_string();
    assert!(left.contains("generators/make.py"), "{left}");
    assert!(!left.contains("tools/release.py"), "{left}");

    // A migration that has a unit there goes on with it.
    project.write("app/core.py", b"\n");
    project.write(
        "riir.migrate.toml",
        b"[unit.\"tools/release\"]\nstatus = \"pinned\"\n",
    );
    let left = project.scan().0["left_out"].to_string();
    assert!(!left.contains("tools/release.py"), "{left}");
    project.write("riir.migrate.toml", b"");

    // Without a contract that says what the program is, everything counts.
    project.write(
        "riir.toml",
        contract.replace("-m app", "-m nowhere").as_bytes(),
    );
    assert!(
        project.scan().0["left_out"]
            .as_array()
            .is_none_or(Vec::is_empty)
    );
}
