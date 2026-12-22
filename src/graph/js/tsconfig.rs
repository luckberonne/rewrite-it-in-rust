//! `paths` and `baseUrl` of `tsconfig.json` and `jsconfig.json`, through `extends` and
//! `references`.

use super::package::star;
use super::strip_js_comments;
use crate::graph::Project;
use crate::graph::paths::{dir_of, resolve};
use serde_json::Value;

/// The usual names. `tsconfig.base.json` is where Nx keeps the paths of the whole repository.
const NAMES: [&str; 4] = [
    "tsconfig.json",
    "jsconfig.json",
    "tsconfig.base.json",
    "tsconfig.app.json",
];

/// How many files an `extends` may go through: a chain that long is a loop.
const MAX_DEPTH: usize = 16;

/// `@/*` and the paths it may stand for.
type Alias = (String, Vec<String>);

#[derive(Debug, Clone, Default)]
pub(super) struct Config {
    /// Relative to the root of the project.
    base_url: Option<String>,
    /// The directory of the file that sets `paths`, and the patterns in it.
    paths: Option<(String, Vec<Alias>)>,
}

impl Config {
    fn is_empty(&self) -> bool {
        self.base_url.is_none() && self.paths.is_none()
    }

    /// The files an alias may mean, in the order TypeScript tries them.
    pub fn aliases(&self, spec: &str) -> Vec<String> {
        let Some((own_dir, patterns)) = &self.paths else {
            return Vec::new();
        };
        let dir = self.base_url.as_ref().unwrap_or(own_dir);
        // An exact entry wins, then the longest prefix.
        let best = patterns
            .iter()
            .filter_map(|(pattern, targets)| Some((pattern, targets, star(pattern, spec)?)))
            .max_by_key(|(pattern, _, _)| pattern.find('*').unwrap_or(usize::MAX));
        best.map_or_else(Vec::new, |(_, targets, middle)| {
            targets
                .iter()
                .filter_map(|target| resolve(dir, &target.replace('*', middle)))
                .collect()
        })
    }

    /// `components/x` counted from `baseUrl`.
    pub fn under_base_url(&self, spec: &str) -> Option<String> {
        resolve(self.base_url.as_ref()?, spec)
    }
}

/// Finds and reads the files that `extends` names.
pub(super) struct Reader<'a> {
    pub project: &'a Project,
    /// The directory of a package of this repository.
    pub package_dir: &'a dyn Fn(&str) -> Option<&'a str>,
}

impl Reader<'_> {
    /// The configurations of one directory: its own, then the ones it refers to.
    pub fn in_dir(&self, dir: &str) -> Vec<Config> {
        let mut out = Vec::new();
        for name in NAMES {
            let Some(path) = resolve(dir, name) else {
                continue;
            };
            let Some(json) = self.json(&path) else {
                continue;
            };
            out.push(self.load(&json, &path, dir, 0));
            // Vite's template: `tsconfig.json` only lists `tsconfig.app.json` and others.
            let references = json.get("references").and_then(Value::as_array);
            for reference in references.into_iter().flatten() {
                let Some(target) = reference.get("path").and_then(Value::as_str) else {
                    continue;
                };
                if let Some(path) = resolve(dir, target)
                    && let Some((path, json)) = self.file_or_dir(&path)
                {
                    out.push(self.load(&json, &path, dir_of(&path), 0));
                }
            }
        }
        out.retain(|config| !config.is_empty());
        out
    }

    fn json(&self, rel: &str) -> Option<Value> {
        parse_jsonc(&self.project.read(rel)?)
    }

    fn file_or_dir(&self, path: &str) -> Option<(String, Value)> {
        [
            path.to_string(),
            format!("{path}.json"),
            format!("{path}/tsconfig.json"),
        ]
        .into_iter()
        .find_map(|p| {
            let json = self.json(&p)?;
            Some((p, json))
        })
    }

    /// `config_dir` is where the outermost file is: `${configDir}` stands for it.
    fn load(&self, json: &Value, path: &str, config_dir: &str, depth: usize) -> Config {
        let dir = dir_of(path);
        let mut config = Config::default();
        let parents: Vec<&str> = match json.get("extends") {
            Some(Value::String(parent)) => vec![parent],
            Some(Value::Array(parents)) => parents.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        };
        for parent in parents.into_iter().filter(|_| depth < MAX_DEPTH) {
            let Some((path, json)) = self.parent(dir, parent) else {
                continue;
            };
            let inherited = self.load(&json, &path, config_dir, depth + 1);
            config.base_url = inherited.base_url.or(config.base_url);
            config.paths = inherited.paths.or(config.paths);
        }

        let Some(options) = json.get("compilerOptions") else {
            return config;
        };
        let expand = |text: &str| match text.strip_prefix("${configDir}") {
            // An absolute path inside the project, which `resolve` counts from the root.
            Some(rest) => format!("/{config_dir}{rest}"),
            None => text.to_string(),
        };
        if let Some(base) = options.get("baseUrl").and_then(Value::as_str) {
            config.base_url = resolve(dir, &expand(base));
        }
        if let Some(paths) = options.get("paths").and_then(Value::as_object) {
            let patterns = paths
                .iter()
                .filter_map(|(pattern, targets)| {
                    let targets = targets.as_array()?;
                    let targets = targets.iter().filter_map(Value::as_str).map(expand);
                    Some((pattern.clone(), targets.collect()))
                })
                .collect();
            config.paths = Some((dir.to_string(), patterns));
        }
        config
    }

    fn parent(&self, dir: &str, extends: &str) -> Option<(String, Value)> {
        if extends.starts_with('.') {
            return self.file_or_dir(&resolve(dir, extends)?);
        }
        // Anything else is a package. Only the ones in this repository can name its files.
        let (name, sub) = super::package::split(extends);
        self.file_or_dir(&resolve((self.package_dir)(name)?, sub)?)
    }
}

/// JSON with comments and trailing commas.
fn parse_jsonc(content: &str) -> Option<Value> {
    let content = content.strip_prefix('\u{feff}').unwrap_or(content);
    let code = strip_js_comments(content);
    let mut out = String::with_capacity(code.len());
    let mut in_string = false;
    let mut escaped = false;
    for c in code.chars() {
        if in_string {
            in_string = escaped || c != '"';
            escaped = c == '\\' && !escaped;
        } else if c == '"' {
            in_string = true;
        } else if matches!(c, '}' | ']') {
            let kept = out.trim_end().trim_end_matches(',').len();
            out.truncate(kept);
        }
        out.push(c);
    }
    serde_json::from_str(&out).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_json_with_comments_and_trailing_commas() {
        let src =
            "\u{feff}{ // c\n \"a\": [1, 2, ], /* b */ \"u\": \"http://x/*,]\", \"q\": \"\\\"\", }";
        let json = parse_jsonc(src).unwrap();
        assert_eq!(json["a"][1], 2);
        assert_eq!(json["u"], "http://x/*,]");
        assert_eq!(json["q"], "\"");
        assert!(parse_jsonc("{").is_none());
    }

    #[test]
    fn the_longest_prefix_wins() {
        let config = Config {
            base_url: None,
            paths: Some((
                "web".to_string(),
                [
                    ("*", "any/*"),
                    ("@/*", "src/*"),
                    ("@/ui/*", "ui/*"),
                    ("@/ui/x", "x"),
                ]
                .map(|(k, v)| (k.to_string(), vec![v.to_string()]))
                .to_vec(),
            )),
        };
        assert_eq!(config.aliases("@/a"), ["web/src/a"]);
        assert_eq!(config.aliases("@/ui/a"), ["web/ui/a"]);
        assert_eq!(config.aliases("@/ui/x"), ["web/x"]);
        assert_eq!(config.aliases("b"), ["web/any/b"]);
        assert_eq!(config.under_base_url("b"), None);
    }
}
