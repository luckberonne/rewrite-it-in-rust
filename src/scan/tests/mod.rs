//! The report as a whole, on small projects.

use super::*;

#[test]
fn declared_dependencies_count_once_per_name() {
    let hit = |name: &str, declared: bool| DepHit {
        ecosystem: "python",
        name: name.to_string(),
        group: String::new(),
        source: "requirements.txt".to_string(),
        declared,
        dev: false,
    };
    let deps = dedupe_deps(vec![
        hit("requests", true),
        hit("httpx", true),
        hit("urllib3", true),
        hit("Requests", true),
        hit("beautifulsoup4", true),
        hit("bs4", false),
        hit("aiohttp", false),
    ]);
    let names: Vec<&str> = deps.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["beautifulsoup4", "httpx", "requests", "urllib3"]);
}

#[test]
fn zig_projects_are_scanned_and_named() {
    let dir = std::env::temp_dir().join(format!("riir-zig-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("build.zig"), "// build\n").unwrap();
    std::fs::write(dir.join("main.zig"), "// entry\npub fn main() void {}\n").unwrap();
    let report = scan(&dir, &ScanOptions { all_dirs: false }).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(report.languages[0].lang, Lang::Zig);
    assert_eq!(report.build_systems, ["Zig build"]);
    let pros = report.verdict.pros.join("\n");
    assert!(pros.contains("of the code is Zig:"), "{pros}");
}

#[test]
fn qt_translations_are_not_typescript() {
    let dir = std::env::temp_dir().join(format!("riir-qt-ts-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("locale")).unwrap();
    let xml = "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n<!DOCTYPE TS>\n<TS version=\"2.1\">\n<context><name>A</name></context>\n</TS>\n";
    std::fs::write(dir.join("locale/app_es.ts"), xml).unwrap();
    std::fs::write(
        dir.join("locale/app_am.ts"),
        "<TS version=\"2.1\" language=\"am\">\n</TS>\n",
    )
    .unwrap();
    std::fs::write(dir.join("main.ts"), "export const x = 1;\n").unwrap();
    let report = scan(&dir, &ScanOptions { all_dirs: false }).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    let ts = report
        .languages
        .iter()
        .find(|l| l.lang == Lang::TypeScript)
        .unwrap();
    assert_eq!((ts.files, ts.code), (1, 1));
}

/// Writes `files` in a folder of their own, scans it and removes it.
fn scanned(name: &str, files: &[(&str, &str)]) -> ScanReport {
    let dir = std::env::temp_dir().join(format!("riir-{name}-{}", std::process::id()));
    for (rel, content) in files {
        let path = dir.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }
    let report = scan(&dir, &ScanOptions { all_dirs: false }).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    report
}

#[test]
fn helpers_are_not_the_first_targets_nor_runtime_dependencies() {
    let report = scanned(
        "helpers",
        &[
            ("package.json", r#"{"dependencies":{"semver":"1"}}"#),
            ("website/package.json", r#"{"dependencies":{"react":"19"}}"#),
            ("ci/requirements-lint.txt", "cpplint\n"),
            ("scripts/bump.js", "export const bump = 1;\n"),
            ("scripts/shared.js", "export const shared = 1;\n"),
            (
                "src/a.js",
                "import { shared } from '../scripts/shared.js';\nexport const a = shared;\n",
            ),
            ("src/tools/b.js", "export const b = 1;\n"),
            ("docs_src/tutorial.js", "export const t = 1;\n"),
        ],
    );
    let runtime: Vec<&str> = report.runtime_deps().map(|d| d.name.as_str()).collect();
    assert_eq!(runtime, ["semver"]);
    assert!(report.signals.gui_dependencies.is_empty());
    let first: Vec<&str> = report
        .first_targets(10)
        .iter()
        .map(|u| u.id.as_str())
        .collect();
    assert_eq!(first.last(), Some(&"scripts/bump"), "{first:?}");
    assert!(!first.contains(&"docs_src/tutorial"), "{first:?}");
    // The program imports this one, so it is ported before what needs it.
    assert!(first[..2].contains(&"scripts/shared"), "{first:?}");
}

#[test]
fn what_checks_a_ruby_or_python_project_is_no_place_to_start() {
    let report = scanned(
        "checks",
        &[
            ("lib/a.rb", "module A\n  X = 1\nend\n"),
            ("yard/ext.rb", "module Ext\n  Y = 1\nend\n"),
            ("typecheck/t.rb", "module T\n  Z = 1\nend\n"),
            ("typing_tests/check.py", "x = 1\n"),
            ("pkg/__init__.py", ""),
            ("pkg/yard.py", "y = 1\n"),
            (
                "Gemfile",
                "group :typecheck do\n  gem 'steep'\nend\ngem 'rack'\n",
            ),
            ("composer.json", r#"{"require":{"monolog/monolog":"3"}}"#),
            (
                "vendor-bin/cs/composer.json",
                r#"{"require":{"friendsofphp/php-cs-fixer":"3"}}"#,
            ),
        ],
    );
    let mut runtime: Vec<&str> = report.runtime_deps().map(|d| d.name.as_str()).collect();
    runtime.sort_unstable();
    assert_eq!(runtime, ["monolog/monolog", "rack"]);
    let first: Vec<&str> = report
        .first_targets(10)
        .iter()
        .map(|u| u.id.as_str())
        .collect();
    assert_eq!(first.len(), 4, "{first:?}");
    assert!(first[..2].contains(&"pkg/yard"), "{first:?}");
    assert!(
        first[..2].iter().any(|u| u.starts_with("lib/a")),
        "{first:?}"
    );
}

#[test]
fn a_file_scanned_alone_has_its_name() {
    let dir = std::env::temp_dir().join(format!("riir-alone-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let file = dir.join("test_one.py");
    std::fs::write(&file, "def a():\n    return 1\n").unwrap();
    let report = scan(&file, &ScanOptions { all_dirs: false }).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(report.units[0].id, "test_one");
    assert_eq!(report.units[0].files, ["test_one.py"]);
}

#[test]
fn a_website_on_its_own_keeps_its_dependencies() {
    let report = scanned(
        "site-only",
        &[("website/package.json", r#"{"dependencies":{"react":"19"}}"#)],
    );
    assert_eq!(report.runtime_deps().count(), 1);
}

#[test]
fn copied_libraries_in_deps_are_told_apart_by_their_licences() {
    let ours = "Copyright us. Permission is hereby granted, free of charge.\n";
    let theirs = "Copyright them. Permission is hereby granted, free of charge.\n";
    let report = scanned(
        "deps-copies",
        &[
            ("LICENSE", ours),
            (
                "src/server.c",
                "#include \"sds.h\"\n#include \"../deps/hiredis/sds.h\"\nint main(void) { return 0; }\n",
            ),
            ("deps/hiredis/COPYING", theirs),
            ("deps/hiredis/sds.h", "int sds(void);\n"),
            ("deps/hiredis/sds.c", "int sds(void) { return 0; }\n"),
        ],
    );
    assert_eq!(report.total_code, 3);
    let folder = &report.folders_left_out[0];
    assert_eq!(
        (folder.dir.as_str(), folder.files, folder.code),
        ("deps", 2, 2)
    );
    assert_eq!(report.unresolved.imports, 0);
    assert_eq!(report.units[0].vendored, ["../deps/hiredis/sds.h", "sds.h"]);

    // Its own libraries, which carry the project's licence or none, are the program.
    for licence in [("deps/a/LICENSE", ours), ("deps/a/README", theirs)] {
        let report = scanned(
            "deps-own",
            &[("LICENSE", ours), licence, ("deps/a/a.c", "int a;\n")],
        );
        assert_eq!(report.total_code, 1, "{}", licence.0);
        assert!(report.folders_left_out.is_empty());
    }
}

#[test]
fn documentation_and_examples_are_not_the_program() {
    let report = scanned(
        "around",
        &[
            ("lib/app.js", "exports.a = 1;\n"),
            ("lib/demo/kept.js", "exports.b = 2;\n"),
            ("examples/hello/index.js", "a();\nb();\n"),
            ("docs/conf.py", "x = 1\n"),
            ("examples/hello/app.test.js", "t();\n"),
        ],
    );
    assert_eq!((report.total_code, report.test_code), (2, 1));
    let left: Vec<(&str, usize)> = report
        .folders_left_out
        .iter()
        .map(|f| (f.dir.as_str(), f.code))
        .collect();
    assert_eq!(left, [("docs", 1), ("examples", 2)]);
    assert_eq!(
        describe_folders(&report.folders_left_out),
        [
            "3 lines in examples/, docs/ not counted: documentation, examples or benchmarks (--all-dirs counts them)."
        ]
    );

    // Between the sources of a module, `doc/` is one more; next to a manifest, `examples/` is not.
    let report = scanned(
        "around-module",
        &[
            ("crates/core/flags/mod.rs", "mod doc;\n"),
            ("crates/core/flags/doc/help.rs", "fn help() {}\n"),
            ("crates/grep/Cargo.toml", "[package]\nname = \"grep\"\n"),
            ("crates/grep/build.rs", "fn main() {}\n"),
            ("crates/grep/examples/a.rs", "fn main() {}\n"),
        ],
    );
    let left: Vec<&str> = report
        .folders_left_out
        .iter()
        .map(|f| f.dir.as_str())
        .collect();
    assert_eq!(left, ["crates/grep/examples"]);

    // A repository of examples and nothing else is about them.
    let report = scanned("only-examples", &[("examples/a.js", "a();\n")]);
    assert_eq!(report.total_code, 1);
    assert!(report.folders_left_out.is_empty());
}

#[test]
fn private_playgrounds_next_to_a_published_package_are_not_the_program() {
    let private = r#"{"private":true,"dependencies":{"react":"19"}}"#;
    let files = [
        (
            "packages/tool/package.json",
            r#"{"name":"tool","dependencies":{"chalk":"5"}}"#,
        ),
        ("packages/tool/src/main.js", "exports.a = 1;\n"),
        ("packages/tool/__benchmarks__/a.bench.js", "bench();\n"),
        ("playground/package.json", private),
        // Made up by the playground to try things with: it has no flag of its own.
        ("playground/dep/package.json", r#"{"name":"dep"}"#),
        ("playground/dep/index.js", "exports.b = 2;\n"),
        ("playground/app/App.jsx", "a();\nb();\n"),
        ("playground/app/app.test.js", "t();\n"),
    ];
    let report = scanned("playground", &files);
    assert_eq!((report.total_code, report.test_code), (1, 1));
    let runtime: Vec<&str> = report.runtime_deps().map(|d| d.name.as_str()).collect();
    assert_eq!(runtime, ["chalk"]);
    assert_eq!(report.signals.ui_files, 0);
    assert_eq!(report.units.len(), 1);
    assert_eq!(
        describe_folders(&report.folders_left_out),
        [
            "1 line in packages/tool/__benchmarks__/ not counted: documentation, examples or benchmarks (--all-dirs counts them).",
            "3 lines in playground/ not counted: playgrounds with private packages, next to published ones (--all-dirs counts them).",
        ]
    );
}

#[test]
fn a_playground_that_may_be_the_program_counts() {
    let published = r#"{"name":"lib"}"#;
    let private = r#"{"name":"app","private":true}"#;
    for (name, lib, playground) in [
        // It is published itself.
        ("published", published, published),
        // Nothing else is: it may be the application.
        ("alone", private, private),
    ] {
        let report = scanned(
            name,
            &[
                ("packages/lib/package.json", lib),
                ("packages/lib/index.js", "a();\n"),
                ("playground/package.json", playground),
                ("playground/index.js", "b();\n"),
            ],
        );
        assert_eq!(report.total_code, 2, "{name}");
        assert!(report.folders_left_out.is_empty(), "{name}");
    }
    // A folder of that name without any package says nothing.
    let report = scanned(
        "no-package",
        &[
            ("package.json", published),
            ("index.js", "a();\n"),
            ("playground/index.js", "b();\n"),
        ],
    );
    assert_eq!(report.total_code, 2);
}
