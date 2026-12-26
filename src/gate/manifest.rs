//! The parts of `Cargo.toml` that decide what `cargo test` runs and how: a test target that
//! brings its own `main` prints whatever "test result:" it likes, a build script writes code
//! nobody reads, and `required-features` turns a target off. The rest (dependencies, version,
//! new binaries) is what a port edits and is not judged here.

use super::context::Context;
use std::path::Path;
use toml::{Table, Value};

/// Keys of `[package]` that change what is built or tested.
const PACKAGE: &[&str] = &[
    "build",
    "links",
    "autotests",
    "autobenches",
    "autobins",
    "autoexamples",
];
/// Keys of a target (`[lib]`, `[[bin]]`) that turn its tests off or replace their harness.
const TARGET: &[&str] = &[
    "test",
    "doctest",
    "harness",
    "required-features",
    "proc-macro",
];
/// Keys of a `[profile.*]` that change what a test checks.
const PROFILE: &[&str] = &["panic", "debug-assertions", "overflow-checks"];

fn pick(table: Option<&Value>, keys: &[&str]) -> Table {
    let mut out = Table::new();
    if let Some(Value::Table(t)) = table {
        for key in keys {
            if let Some(v) = t.get(*key) {
                out.insert((*key).to_string(), v.clone());
            }
        }
    }
    out
}

/// The sections that matter, by name: the same value means the same judgement. A section with
/// nothing in it is the same as one that is not there.
fn view(manifest: &Table) -> Vec<(String, Value)> {
    let mut out = vec![
        (
            "[package]".to_string(),
            Value::Table(pick(manifest.get("package"), PACKAGE)),
        ),
        (
            "[lib]".to_string(),
            Value::Table(pick(manifest.get("lib"), TARGET)),
        ),
    ];
    if let Some(Value::Array(bins)) = manifest.get("bin") {
        // A new binary is what a port adds: only the keys that switch tests off count.
        let judged: Vec<Value> = bins
            .iter()
            .map(|b| {
                // What `cargo riir driver rust` prints judges the port: not another file instead.
                let driver = b.get("name").and_then(Value::as_str) == Some("riir_call");
                let path: &[&str] = if driver { &["path"] } else { &[] };
                pick(Some(b), &[&["name"], TARGET, path].concat())
            })
            .filter(|t| t.len() > 1)
            .map(Value::Table)
            .collect();
        out.push(("[[bin]]".to_string(), Value::Array(judged)));
    }
    for section in ["test", "patch", "replace"] {
        if let Some(v) = manifest.get(section) {
            out.push((section_name(section), v.clone()));
        }
    }
    // `cargo test` does not run benches or examples: a port adds them (`harness = false` for
    // criterion), and only a `test = true` would bring one into the run.
    for section in ["bench", "example"] {
        if let Some(Value::Array(all)) = manifest.get(section) {
            let judged: Vec<Value> = all
                .iter()
                .map(|t| pick(Some(t), &["name", "test"]))
                .filter(|t| t.contains_key("test"))
                .map(Value::Table)
                .collect();
            out.push((section_name(section), Value::Array(judged)));
        }
    }
    if let Some(Value::Table(profiles)) = manifest.get("profile") {
        // `cargo test` builds with `dev` and `test`; `release` is what `diff` judges by running it.
        for (name, profile) in profiles
            .iter()
            .filter(|(n, _)| matches!(n.as_str(), "dev" | "test"))
        {
            out.push((
                format!("[profile.{name}]"),
                Value::Table(pick(Some(profile), PROFILE)),
            ));
        }
    }
    out.retain(|(_, v)| !is_empty(v));
    out
}

fn section_name(section: &str) -> String {
    match section {
        "patch" | "replace" => format!("[{section}]"),
        _ => format!("[[{section}]]"),
    }
}

fn is_empty(v: &Value) -> bool {
    match v {
        Value::Table(t) => t.is_empty(),
        Value::Array(a) => a.is_empty(),
        _ => false,
    }
}

fn parse(bytes: &[u8]) -> Table {
    toml::from_str(&String::from_utf8_lossy(bytes)).unwrap_or_default()
}

/// The sections of `now` whose judging keys differ from `was`.
pub(super) fn differ(was: &[u8], now: &[u8]) -> Vec<String> {
    let (was, now) = (view(&parse(was)), view(&parse(now)));
    let mut names: Vec<&String> = Vec::new();
    for (name, _) in was.iter().chain(now.iter()) {
        if !names.contains(&name) {
            names.push(name);
        }
    }
    fn find<'a>(all: &'a [(String, Value)], name: &str) -> Option<&'a Value> {
        all.iter().find(|(n, _)| n == name).map(|(_, v)| v)
    }
    names
        .into_iter()
        .filter(|name| find(&was, name) != find(&now, name))
        .cloned()
        .collect()
}

/// What changed in `Cargo.toml` since the base, among the sections that decide what is tested.
pub(super) fn changes(ctx: &Context) -> Vec<String> {
    let Ok(Some(was)) = ctx.base.read(Path::new("Cargo.toml")) else {
        return Vec::new();
    };
    let Ok(now) = std::fs::read(ctx.dir.join("Cargo.toml")) else {
        return Vec::new();
    };
    let sections = differ(&was, &now);
    if sections.is_empty() {
        return Vec::new();
    }
    vec![format!(
        "Cargo.toml: {} changed since the base: they decide what the tests run and how",
        sections.join(", ")
    )]
}

#[cfg(test)]
mod tests {
    use super::differ;

    const BASE: &str = "[package]\nname = \"p\"\nversion = \"0.1.0\"\n\n[dependencies]\nregex = \"1\"\n\n[[bin]]\nname = \"p\"\npath = \"src/main.rs\"\n";

    fn changed(now: &str) -> Vec<String> {
        differ(BASE.as_bytes(), now.as_bytes())
    }

    #[test]
    fn what_a_port_edits_is_not_judged() {
        let now = BASE
            .replace("0.1.0", "0.2.0")
            .replace("regex = \"1\"", "regex = \"1\"\nserde = \"1\"")
            + "\n[[bin]]\nname = \"extra\"\npath = \"src/extra.rs\"\n[profile.release]\nlto = true\n";
        // A new binary is a new `bin`; only its test keys count.
        assert_eq!(changed(&now), Vec::<String>::new());
        let more = now
            + "[profile.release]\npanic = \"abort\"\noverflow-checks = true\n[[bench]]\nname = \"b\"\nharness = false\n[[example]]\nname = \"e\"\n";
        assert_eq!(changed(&more), Vec::<String>::new());
    }

    #[test]
    fn what_decides_the_tests_is() {
        for (edit, section) in [
            ("\n[[bench]]\nname = \"b\"\ntest = true\n", "[[bench]]"),
            ("\n[[test]]\nname = \"it\"\nharness = false\n", "[[test]]"),
            ("\n[lib]\ntest = false\n", "[lib]"),
            (
                "\n[profile.dev]\noverflow-checks = false\n",
                "[profile.dev]",
            ),
            ("\n[patch.crates-io]\nregex = { path = \"x\" }\n", "[patch]"),
        ] {
            assert_eq!(changed(&format!("{BASE}{edit}")), [section], "{edit}");
        }
        let package = BASE.replace(
            "version = \"0.1.0\"",
            "version = \"0.1.0\"\nautotests = false\nbuild = \"tools/mk.rs\"",
        );
        assert_eq!(changed(&package), ["[package]"]);
        let bin = BASE.replace(
            "path = \"src/main.rs\"",
            "path = \"src/main.rs\"\ntest = false",
        );
        assert_eq!(changed(&bin), ["[[bin]]"]);
    }
}
