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
fn a_website_on_its_own_keeps_its_dependencies() {
    let report = scanned(
        "site-only",
        &[("website/package.json", r#"{"dependencies":{"react":"19"}}"#)],
    );
    assert_eq!(report.runtime_deps().count(), 1);
}
