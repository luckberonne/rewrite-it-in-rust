//! `package.json`: the name, the entry points and the dependencies of a package.

use serde_json::Value;

pub(in crate::graph) struct Package {
    /// Where it is, relative to the root of the project.
    pub dir: String,
    manifest: Value,
}

/// Is this version another package of the same repository, or of a folder next to it?
pub(super) fn is_local(version: &str) -> bool {
    ["workspace:", "file:", "link:", "portal:"]
        .iter()
        .any(|protocol| version.starts_with(protocol))
}

impl Package {
    pub fn parse(dir: &str, content: &str) -> Option<Self> {
        let manifest: Value = serde_json::from_str(content).ok()?;
        manifest.is_object().then(|| Self {
            dir: dir.to_string(),
            manifest,
        })
    }

    fn text(&self, key: &str) -> Option<&str> {
        self.manifest.get(key)?.as_str()
    }

    pub fn name(&self) -> Option<&str> {
        self.text("name")
    }

    /// (name, version) of every dependency, whatever it is for.
    pub fn dependencies(&self) -> impl Iterator<Item = (&str, &str)> {
        [
            "dependencies",
            "devDependencies",
            "peerDependencies",
            "optionalDependencies",
        ]
        .iter()
        .filter_map(|key| self.manifest.get(key)?.as_object())
        .flatten()
        .filter_map(|(name, version)| Some((name.as_str(), version.as_str()?)))
    }

    /// The version of a dependency that lives in the same repository, or next to it.
    pub fn local_dependency(&self, name: &str) -> Option<&str> {
        self.dependencies()
            .find(|(n, version)| *n == name && is_local(version))
            .map(|(_, version)| version)
    }

    /// The files that `name` (when `sub` is empty) or `name/sub` may mean, one per condition.
    pub fn entries(&self, sub: &str) -> Vec<String> {
        let mut out = Vec::new();
        if let Some(exports) = self.manifest.get("exports") {
            let key = if sub.is_empty() {
                ".".to_string()
            } else {
                format!("./{sub}")
            };
            let subpaths = exports
                .as_object()
                .filter(|map| map.keys().any(|k| k.starts_with('.')));
            match subpaths {
                Some(map) => out = matching(map, &key),
                None if sub.is_empty() => strings(exports, &mut out),
                None => {}
            }
        }
        if sub.is_empty() {
            let fields = ["source", "module", "main", "browser", "types", "typings"];
            out.extend(fields.iter().filter_map(|f| self.text(f)).map(String::from));
        }
        out
    }

    /// The targets of `#name` in `imports`.
    pub fn private_imports(&self, spec: &str) -> Vec<String> {
        self.manifest
            .get("imports")
            .and_then(Value::as_object)
            .map_or_else(Vec::new, |map| matching(map, spec))
    }
}

/// The targets of `key`: an exact entry, or the longest pattern (`./*`) that covers it.
fn matching(map: &serde_json::Map<String, Value>, key: &str) -> Vec<String> {
    let mut out = Vec::new();
    if let Some(exact) = map.get(key) {
        strings(exact, &mut out);
        return out;
    }
    let best = map
        .iter()
        .filter_map(|(pattern, value)| Some((pattern, value, star(pattern, key)?)))
        .max_by_key(|(pattern, _, _)| pattern.find('*').unwrap_or(pattern.len()));
    if let Some((_, value, middle)) = best {
        strings(value, &mut out);
        // `./dist/*.js` says more about the file than `./dist/index.js`.
        out.sort_by_key(|target| !target.contains('*'));
        for target in &mut out {
            *target = target.replace('*', middle);
        }
    }
    out
}

/// What `*` stands for when `pattern` covers `text`. A pattern without `*` only covers itself.
pub(super) fn star<'t>(pattern: &str, text: &'t str) -> Option<&'t str> {
    let Some((before, after)) = pattern.split_once('*') else {
        return (pattern == text).then_some("");
    };
    text.strip_prefix(before)?.strip_suffix(after)
}

/// Every path under a set of conditions (`import`, `types`, `default`…).
fn strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(s) => out.push(s.clone()),
        Value::Array(items) => items.iter().for_each(|v| strings(v, out)),
        Value::Object(map) => map.values().for_each(|v| strings(v, out)),
        _ => {}
    }
}

/// `@scope/name/sub/path` -> (`@scope/name`, `sub/path`)
pub(super) fn split(spec: &str) -> (&str, &str) {
    let slashes = if spec.starts_with('@') { 2 } else { 1 };
    match spec.match_indices('/').nth(slashes - 1) {
        Some((i, _)) => (&spec[..i], &spec[i + 1..]),
        None => (spec, ""),
    }
}

/// Folders a build writes to, and the flavours inside them (`dist/esm/index.js`).
const OUTPUT: [&str; 12] = [
    "dist", "build", "lib", "out", "output", "es", "esm", "cjs", "umd", "types", "public", "bundle",
];

/// Where the source of a built file may be: `dist/esm/index.js` comes from `src/index.ts`.
pub(super) fn sources_of(target: &str) -> Vec<String> {
    let parts: Vec<&str> = target
        .split('/')
        .filter(|s| !matches!(*s, "" | "."))
        .collect();
    if !parts.first().is_some_and(|first| OUTPUT.contains(first)) {
        return Vec::new();
    }
    (1..parts.len())
        .flat_map(|skipped| {
            let rest = parts[skipped..].join("/");
            [format!("src/{rest}"), rest]
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splits_scoped_names() {
        assert_eq!(split("react"), ("react", ""));
        assert_eq!(split("a/b/c"), ("a", "b/c"));
        assert_eq!(split("@a/b"), ("@a/b", ""));
        assert_eq!(split("@a/b/c/d"), ("@a/b", "c/d"));
        assert_eq!(split("@"), ("@", ""));
    }

    #[test]
    fn reads_entry_points() {
        let package = |manifest: &str| Package::parse("p", manifest).unwrap();
        let p = package(r#"{"main": "dist/a.js", "source": "src/a.ts"}"#);
        assert_eq!(p.entries(""), ["src/a.ts", "dist/a.js"]);
        assert_eq!(p.entries("b"), [""; 0]);
        let p = package(r#"{"exports": {"import": "./i.js", "default": ["./d.js"]}}"#);
        assert_eq!(p.entries(""), ["./d.js", "./i.js"]);
        let p = package(
            r#"{"exports": {".": "./i.js", "./*": {"types": "./index.d.ts", "default": "./dist/*.js"}, "./ui/*": "./ui/*/index.js", "./x": null}}"#,
        );
        assert_eq!(p.entries("b/c"), ["./dist/b/c.js", "./index.d.ts"]);
        assert_eq!(p.entries("ui/b"), ["./ui/b/index.js"]);
        assert_eq!(p.entries("x"), [""; 0]);
        let p = package(r##"{"imports": {"#a": "./a.js", "#lib/*": "./src/lib/*.ts"}}"##);
        assert_eq!(p.private_imports("#lib/b"), ["./src/lib/b.ts"]);
        assert!(Package::parse("p", "[]").is_none());
    }

    #[test]
    fn maps_built_files_to_their_sources() {
        assert_eq!(
            sources_of("./dist/esm/index.js"),
            [
                "src/esm/index.js",
                "esm/index.js",
                "src/index.js",
                "index.js"
            ]
        );
        assert!(sources_of("./src/index.ts").is_empty());
    }
}
