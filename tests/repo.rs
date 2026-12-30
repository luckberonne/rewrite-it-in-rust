//! Repository consistency checks: skills, commands, agents, plugin manifests and generated files.
use std::collections::HashMap;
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
    assert_eq!(count, 14, "README advertises 14 skills");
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
fn mcp_registry_entry_matches_the_npm_package() {
    let read = |p: &str| -> serde_json::Value {
        serde_json::from_str(&fs::read_to_string(root().join(p)).unwrap()).unwrap()
    };
    let server = read("server.json");
    let npm = read("npm/cargo-riir/package.json");
    let version = Some(env!("CARGO_PKG_VERSION"));
    assert_eq!(
        server["version"].as_str(),
        version,
        "bump server.json with Cargo.toml"
    );
    let package = &server["packages"][0];
    assert_eq!(
        package["version"].as_str(),
        version,
        "bump server.json with Cargo.toml"
    );
    assert_eq!(package["registryType"], "npm");
    assert_eq!(package["identifier"], npm["name"]);
    assert_eq!(
        server["name"], npm["mcpName"],
        "the registry checks mcpName"
    );
    assert!(server["description"].as_str().unwrap().chars().count() <= 100);
    let deps = npm["optionalDependencies"].as_object().unwrap();
    assert_eq!(deps.len(), 4);
    let launcher = fs::read_to_string(root().join("npm/cargo-riir/bin/cargo-riir.js")).unwrap();
    for name in deps.keys() {
        assert!(
            launcher.contains(&format!("\"{name}\"")),
            "the launcher must know {name}"
        );
    }
}

fn workflows() -> Vec<(String, String)> {
    let mut found: Vec<(String, String)> = fs::read_dir(root().join(".github/workflows"))
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| (p.display().to_string(), fs::read_to_string(&p).unwrap()))
        .collect();
    found.sort();
    assert!(!found.is_empty());
    found
}

/// A tag can be moved to other code, a commit can't. The version stays in a comment, for people
/// and for Dependabot.
#[test]
fn workflows_pin_actions_to_commits() {
    for (path, text) in workflows() {
        for line in text.lines() {
            let line = line.trim_start().trim_start_matches("- ");
            let Some(action) = line.strip_prefix("uses: ").filter(|a| !a.starts_with("./")) else {
                continue;
            };
            let pinned = action
                .split_once('@')
                .and_then(|(_, reference)| reference.split_once(" # v"))
                .is_some_and(|(sha, version)| {
                    sha.len() == 40
                        && sha.chars().all(|c| c.is_ascii_hexdigit())
                        && version.starts_with(|c: char| c.is_ascii_digit())
                });
            assert!(
                pinned,
                "{path}: {action}: write `owner/action@<commit> # vX.Y.Z`"
            );
        }
    }
}

/// npm, binstall and the action download archives by name: each one must be in the next release.
#[test]
fn installers_only_ask_for_archives_the_release_has() {
    let read = |p: &str| fs::read_to_string(root().join(p)).unwrap();
    let built = read(".github/workflows/build-binaries.yml");
    let triple = regex::Regex::new(r"(?:x86_64|aarch64)-[a-z]+-[a-z]+(?:-[a-z]+)?").unwrap();
    for path in ["npm/build.mjs", "Cargo.toml", "action.yml"] {
        let text = read(path);
        let targets: Vec<&str> = triple.find_iter(&text).map(|m| m.as_str()).collect();
        assert!(!targets.is_empty(), "{path}");
        for target in targets {
            assert!(
                built.contains(&format!("target: {target}\n")),
                "{path}: nothing builds {target}"
            );
        }
    }
}

/// Whoever controls a step has what its job may do: a job that needs more than reading asks for it.
#[test]
fn workflows_start_with_a_read_only_token() {
    for (path, text) in workflows() {
        let mut lines = text.lines().skip_while(|l| !l.starts_with("permissions:"));
        let first = lines
            .next()
            .unwrap_or_else(|| panic!("{path}: no top-level permissions"));
        assert!(
            ["permissions:", "permissions: {}"].contains(&first),
            "{path}: {first}"
        );
        for line in lines.take_while(|l| l.starts_with(' ')) {
            assert!(
                line.ends_with(": read"),
                "{path}: `{}` belongs in the job that needs it",
                line.trim()
            );
        }
    }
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

/// Crates RustSec calls unmaintained in every version that is not explicitly unaffected.
fn unmaintained(db: &Path) -> HashMap<String, String> {
    let mut found = HashMap::new();
    for dir in fs::read_dir(db.join("crates")).unwrap() {
        for file in fs::read_dir(dir.unwrap().path()).unwrap() {
            let text = fs::read_to_string(file.unwrap().path()).unwrap();
            let Some(header) = text
                .strip_prefix("```toml\n")
                .and_then(|t| t.split("```").next())
            else {
                continue;
            };
            let doc: toml::Table = header.parse().unwrap();
            let advisory = &doc["advisory"];
            let some = |key: &str| {
                doc["versions"]
                    .get(key)
                    .and_then(|v| v.as_array())
                    .is_some_and(|v| !v.is_empty())
            };
            if advisory.get("informational").and_then(|i| i.as_str()) == Some("unmaintained")
                && advisory.get("withdrawn").is_none()
                && !some("patched")
                && !some("unaffected")
            {
                let text = |key: &str| advisory[key].as_str().unwrap().to_string();
                found.insert(text("package"), text("id"));
            }
        }
    }
    found
}

/// Needs a checkout of https://github.com/rustsec/advisory-db, so it runs in its own workflow:
/// `RUSTSEC_DB=path cargo test --test repo recommended_crates_are_maintained -- --ignored`
#[test]
#[ignore = "needs RUSTSEC_DB, a checkout of rustsec/advisory-db"]
fn recommended_crates_are_maintained() {
    let db = std::env::var_os("RUSTSEC_DB").expect("RUSTSEC_DB is not set");
    let advisories = unmaintained(Path::new(&db));
    assert!(advisories.len() > 100, "is this advisory-db?");
    let mut problems = Vec::new();
    for entry in cargo_riir::cratemap::map().entries() {
        for name in &entry.crates {
            if let Some(id) = advisories.get(name) {
                problems.push(format!(
                    "data/crate-map.toml: {name} ({id}) for {} {}",
                    entry.from, entry.names[0]
                ));
            }
        }
    }
    // In the skills, the last column of a table is the Rust side.
    for dir in fs::read_dir(root().join("skills")).unwrap() {
        let path = dir.unwrap().path().join("SKILL.md");
        for (n, line) in fs::read_to_string(&path).unwrap().lines().enumerate() {
            let Some(cell) = line
                .strip_prefix('|')
                .and_then(|l| l.trim_end().trim_end_matches('|').rsplit('|').next())
            else {
                continue;
            };
            for name in cell.split('`').skip(1).step_by(2) {
                if let Some(id) = advisories.get(name) {
                    problems.push(format!("{}:{}: {name} ({id})", path.display(), n + 1));
                }
            }
        }
    }
    problems.sort();
    assert!(
        problems.is_empty(),
        "unmaintained crates recommended:\n{}",
        problems.join("\n")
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

/// A unit waiting on an unbroken cycle is not a first target, even when its wave is low.
#[test]
fn first_targets_never_wait_on_a_cycle() {
    let dir = std::env::temp_dir().join(format!("riir-cycle-{}", std::process::id()));
    for (rel, content) in [
        (
            "web/a.ts",
            "import { b } from './b'\nexport const a = () => b\n",
        ),
        (
            "web/b.ts",
            "import { a } from './a'\nexport const b = () => a\n",
        ),
        ("web/c.ts", "import { a } from './a'\nexport const c = a\n"),
        ("web/f.ts", "import { c } from './c'\nexport const f = c\n"),
        ("web/d.ts", "export const d = 1\n"),
        ("web/e.ts", "import { d } from './d'\nexport const e = d\n"),
    ] {
        let path = dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    let report = cargo_riir::scan::scan(&dir, &Default::default());
    fs::remove_dir_all(&dir).ok();
    let report = report.unwrap();
    assert_eq!(report.cycles.len(), 1, "{:?}", report.cycles);
    let mut targets: Vec<&str> = report
        .first_targets(10)
        .iter()
        .map(|u| u.id.as_str())
        .collect();
    targets.sort();
    assert_eq!(targets, ["web/d", "web/e"]);
}

/// Same stem, different languages: two units, and imports find the right one.
#[test]
fn same_stem_in_two_languages_stays_two_units() {
    let dir = std::env::temp_dir().join(format!("riir-stem-{}", std::process::id()));
    for (rel, content) in [
        ("src/foo.js", "export const foo = 1\n"),
        ("src/foo.py", "FOO = 1\n"),
        ("src/app.js", "import { foo } from './foo'\n"),
        ("src/main.py", "from src import foo\n"),
        ("src/util.c", "int util(void) { return 1; }\n"),
        ("src/util.h", "int util(void);\n"),
    ] {
        let path = dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    let report = cargo_riir::scan::scan(&dir, &Default::default());
    fs::remove_dir_all(&dir).ok();
    let report = report.unwrap();
    let mut foo: Vec<(&str, &str)> = report
        .units
        .iter()
        .filter(|u| u.id.starts_with("src/foo"))
        .map(|u| (u.id.as_str(), u.language.as_str()))
        .collect();
    foo.sort();
    assert_eq!(foo.len(), 2, "{foo:?}");
    assert_ne!(foo[0].1, foo[1].1, "{foo:?}");
    let unit = |id: &str| report.units.iter().find(|u| u.id == id).unwrap();
    let js = foo.iter().find(|u| u.1 == "JavaScript").unwrap().0;
    let py = foo.iter().find(|u| u.1 == "Python").unwrap().0;
    assert_eq!(unit("src/app").depends_on, [js]);
    assert_eq!(unit("src/main").depends_on, [py]);
    assert_eq!(
        unit("src/util").files.len(),
        2,
        "C source and header stay one unit"
    );
}

/// A Rust project with a script or two around gets no migration plan for the scripts.
#[test]
fn plan_for_a_rust_project_does_not_suggest_migrating() {
    let dir = std::env::temp_dir().join(format!("riir-already-{}", std::process::id()));
    let mut lib = String::new();
    for i in 0..300 {
        lib.push_str(&format!("pub fn f{i}() -> u32 {{ {i} }}\n"));
    }
    for (rel, content) in [
        ("Cargo.toml", "[package]\nname = \"x\"\n".to_string()),
        ("src/lib.rs", lib),
        ("scripts/gen.py", "print('hi')\n".to_string()),
    ] {
        let path = dir.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, content).unwrap();
    }
    let report = cargo_riir::scan::scan(&dir, &Default::default());
    fs::remove_dir_all(&dir).ok();
    let report = report.unwrap();
    let md = cargo_riir::plan::render(
        &report,
        &cargo_riir::plan::PlanOptions {
            per_wave: 0,
            path: std::path::Path::new("."),
            all_dirs: false,
        },
    );
    assert!(
        md.contains("Already Rust: there is nothing to migrate"),
        "{md}"
    );
    assert!(md.contains("(Python)"), "{md}");
    assert!(!md.contains("Migration waves"), "{md}");
    assert!(!md.contains("pyo3"), "{md}");
}

#[test]
fn readme_counts_match_the_plugin_and_the_plugin_ships_its_hooks() {
    let readme = fs::read_to_string(root().join("README.md")).unwrap();
    let skills = fs::read_dir(root().join("skills")).unwrap().count();
    let (commands, agents) = (md_files("commands").len(), md_files("agents").len());
    let line = format!("{skills} skills, {commands} `/riir:*` commands, {agents} agents");
    assert!(readme.contains(&line), "README should say: {line}");
    for name in ["README.es.md", "README.zh-CN.md"] {
        let text = fs::read_to_string(root().join(name)).unwrap();
        assert!(
            text.contains(&format!("{skills}")) && text.contains(&format!("{commands}")),
            "{name}: counts"
        );
    }
    for file in [
        "commands/migrate.md",
        "agents/case-pinner.md",
        "skills/semi-automatic-migration/SKILL.md",
    ] {
        assert!(root().join(file).is_file(), "{file}");
    }
    let hooks: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(root().join("hooks/hooks.json")).unwrap())
            .unwrap();
    for event in ["PreToolUse", "Stop", "SessionStart"] {
        assert!(hooks["hooks"][event].is_array(), "{event}");
    }
}

/// A round of polish is followed to the letter: a `gate` without the original fails on `audit`, and
/// code moved without a test is moved blind.
#[test]
fn the_polish_round_names_the_original_and_tests_before_moving_code() {
    let text = fs::read_to_string(root().join("skills/semi-automatic-migration/SKILL.md")).unwrap();
    let polish = text
        .split("\n## ")
        .find(|section| section.starts_with("Polish"))
        .unwrap();
    for said in [
        "--original <the original's folder>",
        "Before you move or rewrite code, see that a test covers it",
    ] {
        assert!(polish.contains(said), "{said}");
    }
}

/// What well-known projects depend on has to be in the map: these are the runtime dependencies of
/// axios, and one of each other kind of answer.
#[test]
fn crate_map_knows_common_dependencies() {
    let map = cargo_riir::cratemap::map();
    for (ecosystem, name) in [
        ("npm", "follow-redirects"),
        ("npm", "form-data"),
        ("npm", "https-proxy-agent"),
        ("npm", "@rollup/plugin-json"),
        ("php", "psr/log"),
        ("php", "symfony/polyfill-mbstring"),
        ("nuget", "MailKit"),
        ("maven", "micrometer-registry-prometheus"),
        ("python", "feedparser"),
        ("python", "Flask-Babel"),
        ("go", "golang.org/x/sys"),
        ("go", "github.com/klauspost/compress"),
        ("go", "go.etcd.io/bbolt"),
        ("go", "gopkg.in/natefinch/lumberjack.v2"),
        ("c", "X11"),
        ("c", "Gettext"),
        ("c", "libdrm"),
        ("c", "systemd"),
        ("c", "glib-2.0"),
        ("c", "libpcre2-8"),
        ("c", "qtbase"),
        ("c", "sys/epoll"),
        ("c", "zlib-ng"),
        ("c", "libevent_core"),
    ] {
        assert!(map.lookup(ecosystem, name).is_some(), "{ecosystem}: {name}");
    }
}
