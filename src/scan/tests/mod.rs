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
