//! Dependencies that can run code that is not Rust: interpreters, compilers called by the build
//! and loaders of native libraries. A port may need them; it may also run the original in them.

use serde::Serialize;
use toml::{Table, Value};

/// A dependency that can run the original.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Runtime {
    pub manifest: String,
    #[serde(rename = "crate")]
    pub name: String,
    /// What it can run.
    pub runs: &'static str,
    /// Only with a feature on.
    pub optional: bool,
}

const RUNTIMES: &[(&str, &[&str])] = &[
    (
        "Python",
        &[
            "cpython",
            "inline-python",
            "pyembed",
            "pyo3",
            "python3-sys",
            "rustpython",
            "rustpython-vm",
        ],
    ),
    (
        "JavaScript",
        &[
            "boa_engine",
            "deno_core",
            "deno_runtime",
            "ducc",
            "javascriptcore-rs",
            "js-sandbox",
            "libquickjs-sys",
            "mini-v8",
            "mozjs",
            "nova_vm",
            "quick-js",
            "quickjs-rusty",
            "quickjs_runtime",
            "rquickjs",
            "rusty_jsc",
            "rusty_v8",
            "rustyscript",
            "v8",
        ],
    ),
    ("Lua", &["hlua", "luajit", "mlua", "piccolo", "rlua"]),
    ("Ruby", &["artichoke", "magnus", "rb-sys", "rutie"]),
    ("PHP", &["ext-php-rs"]),
    ("Perl", &["libperl-rs"]),
    ("Java", &["duchess", "j4rs", "jni", "robusta_jni"]),
    (".NET", &["hostfxr-sys", "netcorehost"]),
    ("Go", &["gobuild", "rust2go"]),
    ("R", &["extendr-api", "extendr-engine"]),
    ("Julia", &["jlrs"]),
    ("Tcl", &["molt", "tcl"]),
    ("shell scripts", &["brush-core"]),
    (
        "WebAssembly",
        &[
            "extism",
            "tinywasm",
            "wasm3",
            "wasmedge-sdk",
            "wasmer",
            "wasmi",
            "wasmtime",
        ],
    ),
    (
        "C or C++, compiled by the build",
        &[
            "autotools",
            "cc",
            "cmake",
            "cpp",
            "cpp_build",
            "cxx-build",
            "inline-c",
            "meson",
        ],
    ),
    (
        "native libraries, loaded at run time",
        &["dlopen", "dlopen2", "libloading", "sharedlib"],
    ),
];

fn runs(name: &str) -> Option<&'static str> {
    // Cargo takes `rusty-v8` and `rusty_v8` for the same crate.
    let same = |known: &&str| known.replace('-', "_") == name.replace('-', "_");
    RUNTIMES
        .iter()
        .find_map(|(what, crates)| crates.iter().any(same).then_some(*what))
}

/// The runtimes a `Cargo.toml` asks for, or `None` if it can't be read. Those of tests
/// (`dev-dependencies`) do not ship.
pub(super) fn in_manifest(path: &str, text: &str) -> Option<Vec<Runtime>> {
    let doc = text.parse::<Table>().ok()?;
    let per_target = doc.get("target").and_then(Value::as_table);
    // A member that says `py = { workspace = true }` doesn't show which crate that is.
    let shared = doc.get("workspace").and_then(|w| w.get("dependencies"));
    let renamed = shared
        .and_then(Value::as_table)
        .into_iter()
        .flatten()
        .filter(|(_, spec)| spec.get("package").is_some());
    let mut found: Vec<Runtime> = per_target
        .into_iter()
        .flat_map(Table::values)
        .filter_map(Value::as_table)
        .chain([&doc])
        .flat_map(|t| ["dependencies", "build-dependencies"].map(|key| t.get(key)))
        .flatten()
        .filter_map(Value::as_table)
        .flatten()
        .chain(renamed)
        .filter_map(|(key, spec)| {
            // `py = { package = "pyo3" }`
            let name = spec.get("package").and_then(Value::as_str).unwrap_or(key);
            Some(Runtime {
                manifest: path.to_string(),
                name: name.to_string(),
                runs: runs(name)?,
                optional: spec.get("optional").and_then(Value::as_bool) == Some(true),
            })
        })
        .collect();
    found.sort();
    found.dedup();
    Some(found)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_what_can_run_other_code() {
        let manifest = r#"
[dependencies]
serde = "1"
py = { package = "pyo3", version = "0.28", features = ["auto-initialize"] }
mlua.workspace = true
v8 = { version = "1", optional = true }
[target.'cfg(unix)'.dependencies]
libloading = "0.8"
[build-dependencies]
cc = "1"
[dev-dependencies]
rustpython-vm = "0.4"
[workspace.dependencies]
wasmtime = "1"
js = { version = "0.9", package = "boa_engine" }
"#;
        let found: Vec<(String, &str, bool)> = in_manifest("Cargo.toml", manifest)
            .into_iter()
            .flatten()
            .map(|r| (r.name, r.runs, r.optional))
            .collect();
        let expected = [
            ("boa_engine", "JavaScript", false),
            ("cc", "C or C++, compiled by the build", false),
            ("libloading", "native libraries, loaded at run time", false),
            ("mlua", "Lua", false),
            ("pyo3", "Python", false),
            ("v8", "JavaScript", true),
        ];
        assert_eq!(found, expected.map(|(n, r, o)| (n.to_string(), r, o)));
        assert!(in_manifest("Cargo.toml", "not toml").is_none());
    }
}
