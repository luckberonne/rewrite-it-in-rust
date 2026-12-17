//! The embedded "what's the Rust version of X?" table (data/crate-map.toml).

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::OnceLock;

const RAW: &str = include_str!("../data/crate-map.toml");

/// Ecosystems in display order, with human names.
pub const ECOSYSTEMS: [(&str, &str); 9] = [
    ("python", "Python (PyPI)"),
    ("npm", "JavaScript / TypeScript (npm)"),
    ("go", "Go"),
    ("maven", "Java / Kotlin (Maven, Gradle)"),
    ("nuget", "C# / .NET (NuGet)"),
    ("ruby", "Ruby (gems)"),
    ("php", "PHP (Composer)"),
    ("c", "C / C++ libraries"),
    ("concept", "Concepts (any language)"),
];

#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Entry {
    pub from: String,
    pub names: Vec<String>,
    pub crates: Vec<String>,
    #[serde(default)]
    pub note: String,
}

#[derive(Deserialize)]
struct RawFile {
    entry: Vec<Entry>,
}

pub struct CrateMap {
    entries: Vec<Entry>,
    exact: HashMap<(String, String), usize>,
    /// npm scopes declared as "@scope/*".
    scopes: HashMap<(String, String), usize>,
}

static MAP: OnceLock<CrateMap> = OnceLock::new();

/// The global crate map, parsed once.
pub fn map() -> &'static CrateMap {
    MAP.get_or_init(|| CrateMap::parse(RAW).expect("data/crate-map.toml is valid"))
}

/// Normalise a package name for matching: lowercase, strip version specs,
/// treat `_` and `.` like `-`.
pub fn normalize(name: &str) -> String {
    let trimmed = name.trim();
    let mut end = trimmed.len();
    for (i, ch) in trimmed.char_indices() {
        let is_cut = matches!(ch, '=' | '<' | '>' | '~' | '!' | ';' | '[' | ' ' | '^')
            || (ch == '@' && i > 0);
        if is_cut {
            end = i;
            break;
        }
    }
    trimmed[..end].to_ascii_lowercase().replace(['_', '.'], "-")
}

/// Go import paths: drop `/vN` major-version segments.
fn strip_go_versions(path: &str) -> String {
    path.split('/')
        .filter(|seg| {
            !(seg.len() >= 2
                && seg.starts_with('v')
                && seg[1..].chars().all(|c| c.is_ascii_digit()))
        })
        .collect::<Vec<_>>()
        .join("/")
}

impl CrateMap {
    pub fn parse(raw: &str) -> anyhow::Result<CrateMap> {
        let file: RawFile = toml::from_str(raw)?;
        let mut exact = HashMap::new();
        let mut scopes = HashMap::new();
        for (i, entry) in file.entry.iter().enumerate() {
            for name in &entry.names {
                let lowered = name.to_ascii_lowercase();
                if let Some(scope) = lowered.strip_suffix("/*") {
                    scopes.insert((entry.from.clone(), scope.to_string()), i);
                } else {
                    exact
                        .entry((entry.from.clone(), normalize(name)))
                        .or_insert(i);
                }
            }
        }
        Ok(CrateMap {
            entries: file.entry,
            exact,
            scopes,
        })
    }

    pub fn entries(&self) -> &[Entry] {
        &self.entries
    }

    /// Index of the matching entry (stable identity for de-duplication).
    pub fn lookup_index(&self, ecosystem: &str, name: &str) -> Option<usize> {
        let key = |n: &str| (ecosystem.to_string(), normalize(n));
        if let Some(&i) = self.exact.get(&key(name)) {
            return Some(i);
        }
        match ecosystem {
            "npm" if name.starts_with('@') => {
                let scope = name.split('/').next().unwrap_or(name).to_ascii_lowercase();
                self.scopes.get(&(ecosystem.to_string(), scope)).copied()
            }
            "go" => {
                // github.com/labstack/echo/v4/middleware -> github.com/labstack/echo
                let stripped = strip_go_versions(name);
                let mut segments: Vec<&str> = stripped.split('/').collect();
                while !segments.is_empty() {
                    if let Some(&i) = self.exact.get(&key(&segments.join("/"))) {
                        return Some(i);
                    }
                    segments.pop();
                }
                None
            }
            "maven" if name.contains(':') => {
                let artifact = name.split(':').nth(1).unwrap_or(name);
                self.exact.get(&key(artifact)).copied()
            }
            _ => None,
        }
    }

    pub fn lookup(&self, ecosystem: &str, name: &str) -> Option<&Entry> {
        self.lookup_index(ecosystem, name).map(|i| &self.entries[i])
    }

    /// Exact matches across every ecosystem (for `cargo riir crates <name>`).
    pub fn lookup_any(&self, name: &str) -> Vec<&Entry> {
        let mut seen = Vec::new();
        for (eco, _) in ECOSYSTEMS {
            if let Some(i) = self.lookup_index(eco, name)
                && !seen.contains(&i)
            {
                seen.push(i);
            }
        }
        seen.into_iter().map(|i| &self.entries[i]).collect()
    }

    /// Substring search over names, for "did you mean".
    pub fn search(&self, query: &str) -> Vec<&Entry> {
        let q = normalize(query);
        if q.len() < 2 {
            return Vec::new();
        }
        self.entries
            .iter()
            .filter(|e| e.names.iter().any(|n| normalize(n).contains(&q)))
            .take(8)
            .collect()
    }

    /// Markdown reference table, grouped by ecosystem.
    pub fn to_markdown(&self) -> String {
        self.to_markdown_from(None)
    }

    /// The table, or only one ecosystem's part of it.
    pub fn to_markdown_from(&self, from: Option<&str>) -> String {
        let wanted = || {
            ECOSYSTEMS
                .iter()
                .filter(move |(eco, _)| from.is_none_or(|f| f == *eco))
        };
        let mut out = String::new();
        out.push_str("# Rust crate equivalents\n\n");
        out.push_str(
            "<!-- Generated from data/crate-map.toml by `cargo riir crates --all --format markdown`. Do not edit by hand. -->\n\n",
        );
        out.push_str(
            "What to reach for in Rust when the original code uses a given library or idea. \
Crates are listed best-default first. Always check the current version and maintenance status \
on [crates.io](https://crates.io) or [lib.rs](https://lib.rs) before adding one, and prefer `cargo add <crate>` \
so you get the latest release.\n\n",
        );
        out.push_str("Contents: ");
        let toc: Vec<String> = wanted()
            .map(|(_, title)| format!("[{title}](#{})", anchor(title)))
            .collect();
        out.push_str(&toc.join(" · "));
        out.push_str("\n\n");
        for &(eco, title) in wanted() {
            out.push_str(&format!("## {title}\n\n"));
            out.push_str("| Original | Rust | Notes |\n|---|---|---|\n");
            for e in self.entries.iter().filter(|e| e.from == eco) {
                let crates = if e.crates.is_empty() {
                    "—".to_string()
                } else {
                    e.crates
                        .iter()
                        .map(|c| format!("`{}`", cell(c)))
                        .collect::<Vec<_>>()
                        .join(", ")
                };
                out.push_str(&format!(
                    "| {} | {} | {} |\n",
                    cell(&e.names.join(", ")),
                    crates,
                    cell(&e.note)
                ));
            }
            out.push('\n');
        }
        out
    }
}

fn cell(s: &str) -> String {
    s.replace('|', "\\|")
}

fn anchor(title: &str) -> String {
    title
        .to_lowercase()
        .chars()
        .filter_map(|c| {
            if c.is_alphanumeric() {
                Some(c)
            } else if c == ' ' || c == '-' {
                Some('-')
            } else {
                None
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_map_parses_and_is_well_formed() {
        let m = map();
        assert!(m.entries().len() > 150, "expected a rich table");
        for e in m.entries() {
            assert!(
                ECOSYSTEMS.iter().any(|(eco, _)| *eco == e.from),
                "unknown ecosystem {}",
                e.from
            );
            assert!(!e.names.is_empty());
            assert!(
                !e.crates.is_empty() || !e.note.is_empty(),
                "entry {:?} needs crates or a note",
                e.names
            );
        }
    }

    #[test]
    fn normalizes_names() {
        assert_eq!(normalize("Flask==2.0"), "flask");
        assert_eq!(normalize("python_dateutil>=2"), "python-dateutil");
        assert_eq!(normalize("@aws-sdk/client-s3@3.0.0"), "@aws-sdk/client-s3");
        assert_eq!(normalize("socket.io"), "socket-io");
    }

    #[test]
    fn looks_up_across_ecosystems() {
        let m = map();
        assert!(
            m.lookup("python", "requests")
                .unwrap()
                .crates
                .contains(&"reqwest".to_string())
        );
        assert!(m.lookup("python", "PyYAML").is_some());
        assert!(m.lookup("npm", "@aws-sdk/client-s3").is_some());
        assert!(m.lookup("go", "github.com/labstack/echo/v4").is_some());
        assert!(m.lookup("go", "net/http/httptest").is_some());
        assert!(
            m.lookup("maven", "com.fasterxml.jackson.core:jackson-databind")
                .is_some()
        );
        assert!(m.lookup("c", "CURL").is_some());
        assert!(m.lookup("python", "definitely-not-a-package").is_none());
        assert!(!m.lookup_any("numpy").is_empty());
    }

    #[test]
    fn markdown_has_every_ecosystem() {
        let md = map().to_markdown();
        for (_, title) in ECOSYSTEMS {
            assert!(md.contains(&format!("## {title}")));
        }
    }
}
