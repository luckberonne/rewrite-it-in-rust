//! Repository consistency checks: skills, commands, agents, plugin manifests and generated files.
use std::fs;
use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
}

/// Split `---\n<frontmatter>\n---\n<body>` and return the top-level `key: value` pairs and the body.
fn frontmatter(path: &Path) -> (Vec<(String, String)>, String) {
    let text = fs::read_to_string(path).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
    let rest = text
        .strip_prefix("---\n")
        .unwrap_or_else(|| panic!("{}: must start with ---", path.display()));
    let end = rest
        .find("\n---\n")
        .unwrap_or_else(|| panic!("{}: unterminated frontmatter", path.display()));
    let keys = rest[..end]
        .lines()
        .filter(|l| !l.starts_with([' ', '\t']) && !l.trim().is_empty())
        .map(|l| {
            let (k, v) = l
                .split_once(':')
                .unwrap_or_else(|| panic!("{}: bad frontmatter line {l:?}", path.display()));
            (k.trim().to_string(), v.trim().to_string())
        })
        .collect();
    (keys, rest[end + 5..].to_string())
}

fn get<'a>(keys: &'a [(String, String)], key: &str) -> Option<&'a str> {
    keys.iter().find(|(k, _)| k == key).map(|(_, v)| v.as_str())
}

fn md_files(dir: &str) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = fs::read_dir(root().join(dir))
        .unwrap()
        .map(|e| e.unwrap().path())
        .filter(|p| p.extension().is_some_and(|e| e == "md"))
        .collect();
    v.sort();
    v
}

#[test]
fn skills_follow_the_agent_skills_spec() {
    let allowed = [
        "name",
        "description",
        "license",
        "metadata",
        "allowed-tools",
        "compatibility",
    ];
    let mut count = 0;
    for entry in fs::read_dir(root().join("skills")).unwrap() {
        let dir = entry.unwrap().path();
        if !dir.is_dir() {
            continue;
        }
        count += 1;
        let dir_name = dir.file_name().unwrap().to_str().unwrap().to_string();
        let skill = dir.join("SKILL.md");
        assert!(skill.exists(), "{dir_name}: missing SKILL.md");
        let (keys, body) = frontmatter(&skill);
        for (k, _) in &keys {
            assert!(
                allowed.contains(&k.as_str()),
                "{dir_name}: unexpected frontmatter key {k}"
            );
        }
        let name = get(&keys, "name").expect("name");
        assert_eq!(name, dir_name, "skill name must match its directory");
        assert!(name.len() <= 64);
        assert!(
            name.split('-').all(|p| !p.is_empty()
                && p.chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())),
            "{name}: lowercase letters, digits and single hyphens only"
        );
        let description = get(&keys, "description").expect("description");
        assert!(
            !description.is_empty() && description.chars().count() <= 1024,
            "{name}: description length"
        );
        assert!(
            body.lines().count() < 500,
            "{name}: keep SKILL.md under 500 lines"
        );
        // Relative links inside the skill must resolve.
        for (i, _) in body.match_indices("](") {
            let target = &body[i + 2..];
            let target = &target[..target.find(')').unwrap()];
            if target.starts_with("http") || target.starts_with('#') {
                continue;
            }
            assert!(dir.join(target).exists(), "{name}: broken link {target}");
        }
    }
    assert_eq!(count, 13, "README advertises 13 skills");
}

#[test]
fn commands_and_agents_have_frontmatter() {
    for cmd in md_files("commands") {
        let (keys, body) = frontmatter(&cmd);
        assert!(
            get(&keys, "description").is_some_and(|d| !d.is_empty()),
            "{}",
            cmd.display()
        );
        assert!(!body.trim().is_empty());
    }
    for agent in md_files("agents") {
        let (keys, _) = frontmatter(&agent);
        let stem = agent.file_stem().unwrap().to_str().unwrap();
        assert_eq!(get(&keys, "name"), Some(stem), "{}", agent.display());
        assert!(get(&keys, "description").is_some_and(|d| !d.is_empty()));
    }
}

#[test]
fn plugin_and_marketplace_agree() {
    let read = |p: &str| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(root().join(p)).unwrap()).unwrap()
    };
    let plugin = read(".claude-plugin/plugin.json");
    let market = read(".claude-plugin/marketplace.json");
    let entry = &market["plugins"][0];
    assert_eq!(entry["name"], plugin["name"]);
    assert_eq!(entry["source"], "./");
    assert_eq!(
        plugin["version"].as_str(),
        Some(env!("CARGO_PKG_VERSION")),
        "bump plugin.json with Cargo.toml"
    );
}

#[test]
fn crate_map_reference_is_up_to_date() {
    let on_disk =
        fs::read_to_string(root().join("skills/rust-crate-equivalents/references/crate-map.md"))
            .unwrap();
    let generated = cargo_riir::cratemap::map().to_markdown();
    assert!(
        on_disk == generated,
        "skills/rust-crate-equivalents/references/crate-map.md is stale: run \
         `cargo run -- crates --all --format markdown > skills/rust-crate-equivalents/references/crate-map.md`"
    );
}

/// The site generator is part of the all-Rust pitch, so its tree keeps no
/// separate CSS or JavaScript source files.
#[test]
fn site_generator_sources_are_rust_only() {
    fn visit(dir: &Path, files: &mut Vec<PathBuf>) {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                visit(&path, files);
            } else {
                files.push(path);
            }
        }
    }

    let src = root().join("site").join("src");
    let mut files = Vec::new();
    visit(&src, &mut files);
    assert!(!files.is_empty(), "site/src is missing");
    for file in files {
        assert_eq!(
            file.extension().and_then(|e| e.to_str()),
            Some("rs"),
            "{}: keep site/src Rust-only by embedding CSS/JS in assets.rs",
            file.display()
        );
    }
}

/// `example`, `samples` or `testing` in a package name do not make the code an
/// example or a test.
#[test]
fn scan_reads_jvm_packages_with_reserved_words() {
    let dir = std::env::temp_dir().join(format!("riir-jvm-{}", std::process::id()));
    for rel in [
        "src/main/java/com/example/A.java",
        "src/main/java/org/acme/samples/B.java",
        "src/main/java/org/acme/testing/C.java",
        "src/main/kotlin/demo/target/D.kt",
        "src/com/example/E.java",
        "src/test/java/com/acme/F.java",
        "examples/src/main/java/com/acme/G.java",
    ] {
        let path = dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, "class X {}\n").unwrap();
    }
    let report = cargo_riir::scan::scan(&dir, &Default::default()).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    let mut units: Vec<&str> = report
        .units
        .iter()
        .filter_map(|u| u.id.rsplit('/').next())
        .collect();
    units.sort_unstable();
    assert_eq!(units, ["A", "B", "C", "D", "E"]);
}

/// Generated code, build scripts and a repository's own packages are not work to port.
#[test]
fn scan_ignores_what_nobody_would_port() {
    let dir = std::env::temp_dir().join(format!("riir-own-{}", std::process::id()));
    for (rel, content) in [
        (
            "package.json",
            r#"{"name":"@me/app","dependencies":{"@me/core":"1","zod":"1"}}"#,
        ),
        ("packages/core/package.json", r#"{"name":"@me/core"}"#),
        ("vite.config.ts", "export default {}\n"),
        ("build.gradle.kts", "plugins {}\n"),
        ("src/app.ts", "export const a = 1\n"),
        (
            "src/schema.ts",
            "// Code generated by x. DO NOT EDIT.\nexport const s = 1\n",
        ),
        ("Migrations/1.Designer.cs", "class M {}\n"),
        ("scripts/test-votes.ts", "export const t = 1\n"),
    ] {
        let path = dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    let report = cargo_riir::scan::scan(&dir, &Default::default()).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    let units: Vec<&str> = report.units.iter().map(|u| u.id.as_str()).collect();
    assert_eq!(units, ["src/app"]);
    assert_eq!(report.generated_files, 2);
    assert!(report.test_code > 0);
    let deps: Vec<&str> = report
        .dependencies
        .iter()
        .map(|d| d.name.as_str())
        .collect();
    assert_eq!(deps, ["zod"]);
}

/// A verdict must be about the code that is there, whatever it is written in.
#[test]
fn scan_sees_other_languages_and_cpp_headers() {
    let dir = std::env::temp_dir().join(format!("riir-lang-{}", std::process::id()));
    for (rel, content) in [
        ("src/Main.hs", "module Main where\nmain = pure ()\n"),
        ("src/a.zig", "const a = 1;\n"),
        ("include/x.h", "namespace x {\nint f();\n}\n"),
        ("src/x.cc", "int main() {}\n"),
        ("test/c.c", "int y;\n"),
        ("src/pure.h", "int g(void);\n"),
        ("web/package.json", "{}"),
        ("web/src/dist/out.js", "var a\n"),
        ("shaders/a.fs", "#version 300 es\n"),
    ] {
        let path = dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    fs::write(dir.join("web/src/package.json"), "{}").unwrap();
    let report = cargo_riir::scan::scan(&dir, &Default::default()).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    let mut languages: Vec<&str> = report
        .languages
        .iter()
        .map(|l| l.language.as_str())
        .collect();
    languages.sort_unstable();
    assert_eq!(languages, ["C", "C++", "Haskell", "Zig"]);
}

/// Perl tests, release tools of other ecosystems and capitalised example folders.
#[test]
fn scan_handles_perl_tests_tooling_and_examples() {
    let dir = std::env::temp_dir().join(format!("riir-tools-{}", std::process::id()));
    for (rel, content) in [
        ("lib/A.pm", "package A;\n1;\n"),
        ("t/basic.t", "ok(1);\n"),
        ("Gemfile", "gem 'fastlane'\n"),
        (
            "CMakeLists.txt",
            "find_package(PkgConfig)\nfind_package(ZLIB)\n",
        ),
        ("Example/app.py", "a = 1\n"),
    ] {
        let path = dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    let report = cargo_riir::scan::scan(&dir, &Default::default()).unwrap();
    fs::remove_dir_all(&dir).unwrap();
    assert!(report.test_code > 0);
    assert!(report.units.iter().all(|u| !u.id.starts_with("Example")));
    let runtime: Vec<&str> = report.runtime_deps().map(|d| d.name.as_str()).collect();
    assert_eq!(runtime, ["ZLIB"]);
}

/// Regressions found by reviewing real projects.
#[test]
fn scan_handles_tricky_layouts() {
    let dir = std::env::temp_dir().join(format!("riir-scan-{}", std::process::id()));
    let write = |rel: &str, body: &str| {
        let path = dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, body).unwrap();
    };
    write(
        "coverage/__init__.py",
        "from coverage import (\n    core,  # c\n)\nimport json\n",
    );
    write("coverage/core.py", "x = 1\n");
    write("coverage/json.py", "x = 1\n");
    write("build/generated.py", "x = 1\n");
    write("docs/requirements.txt", "celery\n");
    write("include/lib/a.h", "int a(void);\n");
    write("src/b.cpp", "#include <lib/a.h>\nint b() { return a(); }\n");
    write(
        "web/c.ts",
        "import type { T } from './d'\n// import x from './d'\n",
    );
    write("web/d.ts", "export type T = 1\n");

    let report = cargo_riir::scan::scan(&dir, &Default::default());
    fs::remove_dir_all(&dir).ok();
    let report = report.unwrap();
    let unit = |id: &str| report.units.iter().find(|u| u.id == id);

    assert_eq!(
        unit("coverage/__init__").unwrap().depends_on,
        ["coverage/core"]
    );
    assert!(unit("build/generated").is_none());
    assert_eq!(report.runtime_deps().count(), 0);
    assert_eq!(unit("src/b").unwrap().depends_on, ["include/lib/a"]);
    assert!(unit("web/c").unwrap().depends_on.is_empty());
}
