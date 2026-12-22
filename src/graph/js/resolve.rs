//! Which module of this repository an import specifier means.

use super::package::{Package, is_local, sources_of, split};
use super::tsconfig::{Config, Reader};
use crate::graph::paths::{ancestors, common_prefix_len, dir_of, resolve};
use crate::graph::{Index, NO_FILE, OUTSIDE, Project, Target, left_out};
use crate::lang::Lang;
use std::collections::{HashMap, HashSet};

const NO_ENTRY: &str = "a package of this repository, but the source file it means was not found";
const UNDECLARED: &str = "no file matches it and no package.json declares it";

/// What an import may write after the name of a script, `.d.ts` first.
const SCRIPT_EXTS: [&str; 13] = [
    ".d.ts", ".d.mts", ".d.cts", ".js", ".mjs", ".cjs", ".jsx", ".ts", ".tsx", ".mts", ".cts",
    ".vue", ".svelte",
];

/// React Native picks one of these for `./button`.
const PLATFORMS: [&str; 4] = [".native", ".ios", ".android", ".web"];

/// Files a bundler lets a script import. They are data, not code to port.
const ASSET_EXTS: [&str; 36] = [
    "css", "scss", "sass", "less", "styl", "pcss", "json", "json5", "yaml", "yml", "toml", "txt",
    "md", "mdx", "html", "svg", "png", "jpg", "jpeg", "gif", "webp", "avif", "ico", "bmp", "mp3",
    "mp4", "webm", "wav", "ogg", "woff", "woff2", "ttf", "otf", "wasm", "graphql", "node",
];

/// Modules that Node.js brings, with or without `node:`.
const BUILTINS: [&str; 42] = [
    "assert",
    "async_hooks",
    "buffer",
    "child_process",
    "cluster",
    "console",
    "constants",
    "crypto",
    "dgram",
    "diagnostics_channel",
    "dns",
    "domain",
    "events",
    "fs",
    "http",
    "http2",
    "https",
    "inspector",
    "module",
    "net",
    "os",
    "path",
    "perf_hooks",
    "process",
    "punycode",
    "querystring",
    "readline",
    "repl",
    "stream",
    "string_decoder",
    "sys",
    "timers",
    "tls",
    "trace_events",
    "tty",
    "url",
    "util",
    "v8",
    "vm",
    "wasi",
    "worker_threads",
    "zlib",
];

/// Modules that SvelteKit and Docusaurus provide, which no package.json declares.
const PROVIDED: [&str; 7] = [
    "$app/",
    "$env/",
    "$service-worker",
    "@docusaurus/",
    "@generated/",
    "@theme/",
    "@theme-original/",
];

/// Test data and templates borrow the names of real packages.
fn is_fixture(dir: &str) -> bool {
    dir.split('/').any(|segment| {
        matches!(
            segment,
            "test" | "tests" | "testdata" | "fixtures" | "__fixtures__" | "__tests__" | "templates"
        )
    })
}

pub(super) fn is_asset(spec: &str) -> bool {
    spec.rsplit_once('.')
        .is_some_and(|(_, ext)| ASSET_EXTS.contains(&ext))
}

pub(super) fn is_script(spec: &str) -> bool {
    SCRIPT_EXTS.iter().any(|ext| spec.ends_with(ext))
}

fn stem(path: &str) -> &str {
    SCRIPT_EXTS
        .iter()
        .find_map(|ext| path.strip_suffix(ext))
        .unwrap_or(path)
}

pub(in crate::graph) struct Resolver<'a> {
    index: &'a Index,
    project: &'a Project,
    /// The `tsconfig.json` files, by directory.
    configs: HashMap<&'a str, Vec<Config>>,
    /// Packages of this repository by name. Examples and templates repeat names.
    by_name: HashMap<&'a str, Vec<&'a Package>>,
    by_dir: HashMap<&'a str, &'a Package>,
    /// Every dependency that some package.json mentions, except the local ones.
    declared: HashSet<&'a str>,
}

impl<'a> Resolver<'a> {
    /// `files` are the scripts of the graph.
    pub fn new(
        index: &'a Index,
        project: &'a Project,
        files: impl Iterator<Item = &'a str>,
    ) -> Self {
        let mut by_name: HashMap<&str, Vec<&Package>> = HashMap::new();
        let mut declared = HashSet::new();
        let mut local = HashSet::new();
        for package in &project.packages {
            if let Some(name) = package.name().filter(|_| !is_fixture(&package.dir)) {
                by_name.entry(name).or_default().push(package);
            }
            for (name, version) in package.dependencies() {
                let name = name.strip_prefix("@types/").unwrap_or(name);
                let set = if is_local(version) {
                    &mut local
                } else {
                    &mut declared
                };
                set.insert(name);
            }
        }
        declared.retain(|name| !local.contains(name));
        let dirs: HashSet<&str> = files.flat_map(|rel| ancestors(dir_of(rel))).collect();
        let package_dir = |name: &str| Some(by_name.get(name)?.first()?.dir.as_str());
        let reader = Reader {
            project,
            package_dir: &package_dir,
        };
        let configs = dirs
            .into_iter()
            .map(|dir| (dir, reader.in_dir(dir)))
            .filter(|(_, configs)| !configs.is_empty())
            .collect();
        Self {
            index,
            project,
            configs,
            by_name,
            by_dir: project
                .packages
                .iter()
                .map(|p| (p.dir.as_str(), p))
                .collect(),
            declared,
        }
    }

    pub fn resolve(&self, from: &str, spec: &str) -> Target {
        // `style-loader!./a.css`, `./a.svg?raw`
        let spec = spec.rsplit('!').next().unwrap_or(spec);
        let spec = spec.split('?').next().unwrap_or(spec);
        if spec.is_empty() {
            return Target::External;
        }
        let target = if spec.starts_with('.') {
            self.relative(from, spec)
        } else {
            self.named(from, spec)
        };
        match target {
            // `./notebook.json` may be `notebook.json.ts`; otherwise it is data.
            Target::Unknown(_) if is_asset(spec) => Target::External,
            other => other,
        }
    }

    fn named(&self, from: &str, spec: &str) -> Target {
        let aliased = self.aliased(from, spec);
        if let Some(Target::Units(units)) = aliased {
            return Target::Units(units);
        }
        self.private(from, spec)
            .or_else(|| self.library(spec))
            .or(aliased)
            .or_else(|| self.workspace(from, spec))
            .or_else(|| self.conventional(from, spec))
            .unwrap_or_else(|| self.unmatched(spec))
    }

    /// What brings names into the scope of this file without an import.
    pub fn implicit(&self, rel: &str) -> Option<&'static str> {
        const TOOLS: [&str; 4] = [
            "nuxt",
            "nuxt-nightly",
            "unplugin-auto-import",
            "unplugin-vue-components",
        ];
        let package = ancestors(dir_of(rel)).find_map(|dir| self.by_dir.get(dir))?;
        TOOLS
            .into_iter()
            .find(|tool| package.dependencies().any(|(name, _)| name == *tool))
    }

    fn relative(&self, from: &str, spec: &str) -> Target {
        let Some(path) = resolve(dir_of(from), spec) else {
            return Target::Unknown(OUTSIDE);
        };
        // `..` and `./` name a directory, even next to a file called like it.
        let directory = spec.ends_with('/') || spec.ends_with("..") || spec == ".";
        let found = if directory {
            self.directory(&path)
        } else {
            self.module(&path)
        };
        found.unwrap_or(Target::Unknown(NO_FILE))
    }

    /// The module at `path`, written with or without its extension.
    fn module(&self, path: &str) -> Option<Target> {
        let stem = stem(path);
        // `./state.svelte` is the component of that name, or else `state.svelte.ts`.
        let unit = self
            .index
            .file(path)
            .or_else(|| self.index.unit(Lang::JavaScript, path))
            .or_else(|| self.index.unit(Lang::JavaScript, stem));
        if let Some(unit) = unit {
            return Some(Target::Units(vec![unit]));
        }
        let platforms: Vec<usize> = PLATFORMS
            .iter()
            .filter_map(|p| self.index.unit(Lang::JavaScript, &format!("{stem}{p}")))
            .collect();
        if !platforms.is_empty() {
            return Some(Target::Units(platforms));
        }
        self.directory(path).or_else(|| self.left_out(stem))
    }

    fn directory(&self, path: &str) -> Option<Target> {
        let index = resolve(path, "index")?;
        if let Some(unit) = self.index.unit(Lang::JavaScript, &index) {
            return Some(Target::Units(vec![unit]));
        }
        // `require('./lib')`, where `lib/package.json` says which file it means.
        let entry = self.by_dir.get(path).and_then(|package| {
            let entries = package.entries("");
            entries.iter().find_map(|entry| {
                let path = stem(entry);
                let unit = self
                    .index
                    .unit(Lang::JavaScript, &resolve(&package.dir, path)?)?;
                Some(Target::Units(vec![unit]))
            })
        });
        entry.or_else(|| self.left_out(&index))
    }

    /// A script that exists but is no unit: a test, an example, generated, or ignored by git.
    fn left_out(&self, stem: &str) -> Option<Target> {
        let exists = |ext: &str| self.project.exists(&format!("{stem}{ext}"));
        let (types, code) = SCRIPT_EXTS.split_at(3);
        if code.iter().any(|ext| exists(ext)) {
            Some(left_out(stem))
        } else if types.iter().any(|ext| exists(ext)) {
            Some(Target::External)
        } else {
            None
        }
    }

    /// `paths` and `baseUrl` of the nearest configuration that leads to a file.
    fn aliased(&self, from: &str, spec: &str) -> Option<Target> {
        let mut fallback = None;
        let configs = ancestors(dir_of(from)).filter_map(|dir| self.configs.get(dir));
        for config in configs.flatten() {
            let aliases = config.aliases(spec);
            for path in aliases.iter().chain(&config.under_base_url(spec)) {
                match self.module(path) {
                    Some(Target::Units(units)) => return Some(Target::Units(units)),
                    other => fallback = fallback.or(other),
                }
            }
        }
        fallback
    }

    /// `#name`, private to a package.
    fn private(&self, from: &str, spec: &str) -> Option<Target> {
        if !spec.starts_with('#') {
            return None;
        }
        let packages = ancestors(dir_of(from)).filter_map(|dir| self.by_dir.get(dir));
        for package in packages {
            let targets = package.private_imports(spec);
            if targets.is_empty() {
                continue;
            }
            let (own, other): (Vec<String>, Vec<String>) =
                targets.into_iter().partition(|t| t.starts_with('.'));
            let own = self.first_source(package, &own);
            return own.or_else(|| {
                let library = other.iter().find(|t| !t.starts_with('#'))?;
                self.library(library)
                    .or_else(|| self.workspace(from, library))
            });
        }
        None
    }

    fn library(&self, spec: &str) -> Option<Target> {
        let (name, _) = split(spec);
        // `node:fs`, `virtual:pwa`, `astro:content`, `https://…`
        let known = spec.contains(':')
            || PROVIDED.iter().any(|prefix| spec.starts_with(prefix))
            || !self.by_name.contains_key(name)
                && (BUILTINS.contains(&name) || self.declared.contains(name));
        known.then_some(Target::External)
    }

    /// Another package of this repository, by its name.
    fn workspace(&self, from: &str, spec: &str) -> Option<Target> {
        let (name, sub) = split(spec);
        let version = ancestors(dir_of(from))
            .filter_map(|dir| self.by_dir.get(dir))
            .find_map(|package| Some((package, package.local_dependency(name)?)));
        if let Some((package, version)) = version
            && let Some((protocol, path)) = version.split_once(':')
            && protocol != "workspace"
        {
            let Some(dir) = resolve(&package.dir, path) else {
                return Some(Target::Unknown(OUTSIDE));
            };
            if let Some(package) = self.by_dir.get(dir.as_str()) {
                return Some(self.entry(package, sub));
            }
        }
        let package = self
            .by_name
            .get(name)
            .and_then(|all| all.iter().max_by_key(|p| common_prefix_len(&p.dir, from)));
        match package {
            Some(package) => Some(self.entry(package, sub)),
            // Declared as part of the monorepo, but what we scan is a piece of it.
            None => version.map(|_| Target::Unknown(OUTSIDE)),
        }
    }

    /// The source file of `package`, or of `package/sub`.
    fn entry(&self, package: &Package, sub: &str) -> Target {
        let entries = package.entries(sub);
        if !entries.is_empty() && entries.iter().all(|t| is_asset(t)) {
            return Target::External;
        }
        // Without an entry that leads somewhere, look where the source usually is.
        let usual = if sub.is_empty() {
            let name = package.name().unwrap_or("");
            let name = name.rsplit('/').next().unwrap_or(name);
            ["index", "src/index", &format!("src/{name}")].map(String::from)
        } else {
            [sub.to_string(), format!("src/{sub}"), format!("lib/{sub}")]
        };
        match self.first_source(package, &entries) {
            Some(Target::Units(units)) => Target::Units(units),
            other => usual
                .iter()
                .filter_map(|path| self.module(&resolve(&package.dir, path)?))
                .find(|t| matches!(t, Target::Units(_)))
                .or(other)
                .unwrap_or(Target::Unknown(NO_ENTRY)),
        }
    }

    /// `targets` are files of `package`, perhaps built from others.
    fn first_source(&self, package: &Package, targets: &[String]) -> Option<Target> {
        let module = |target: &str| self.module(&resolve(&package.dir, target)?);
        let mut units = Vec::new();
        let mut fallback = None;
        for target in targets {
            match module(target) {
                // Each condition (`browser`, `node`…) may be a different file.
                Some(Target::Units(found)) => units.extend(found),
                other => fallback = fallback.or(other),
            }
        }
        if !units.is_empty() {
            return Some(Target::Units(units));
        }
        targets
            .iter()
            .flat_map(|target| sources_of(target))
            .filter_map(|source| module(&source))
            .find(|t| matches!(t, Target::Units(_)))
            .or(fallback)
    }

    /// Aliases that bundlers and frameworks set up outside `tsconfig.json`: they count only
    /// when a file is there.
    fn conventional(&self, from: &str, spec: &str) -> Option<Target> {
        let (rest, bases): (&str, &[&str]) = if let Some(rest) = ["@/", "~/", "@@/", "~~/"]
            .iter()
            .find_map(|prefix| spec.strip_prefix(prefix))
        {
            (rest, &["src", "", "app"])
        } else if let Some(rest) = spec.strip_prefix("$lib") {
            (rest.trim_start_matches('/'), &["src/lib"])
        } else if let Some(rest) = spec.strip_prefix("@site/") {
            (rest, &[""])
        } else {
            (spec, &["", "src"])
        };
        ancestors(dir_of(from))
            .filter(|dir| dir.is_empty() || self.by_dir.contains_key(dir))
            .flat_map(|dir| bases.iter().filter_map(move |base| resolve(dir, base)))
            .filter_map(|base| self.module(&resolve(&base, rest)?))
            .find(|target| matches!(target, Target::Units(_)))
    }

    fn unmatched(&self, spec: &str) -> Target {
        let alias = spec.starts_with(['#', '~', '/', '$']) || spec.starts_with("@/");
        // Without a package.json nothing says which names are libraries.
        if self.project.packages.is_empty() && !alias {
            Target::External
        } else {
            Target::Unknown(UNDECLARED)
        }
    }
}
