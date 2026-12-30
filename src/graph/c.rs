//! C, C++ and Objective-C: a header and its implementation file are one unit.

use super::paths::{self, ancestors, common_prefix_len, dir_of, file_name, join, strip_ext};
use super::{GraphFile, Index, NO_FILE, OUTSIDE, Project, RawImport, Target, left_out};
use crate::lang::Lang;
use crate::{cratemap, deps};
use regex::Regex;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::LazyLock;

static C_INCLUDE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?m)^\s*#\s*(?:include|import)\s*"([^"]+)""#).unwrap());
static C_SYS_INCLUDE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?m)^\s*#\s*(?:include|import)\s*<([^>]+)>").unwrap());

pub(super) fn extract(content: &str, out: &mut Vec<RawImport>) {
    for c in C_INCLUDE.captures_iter(content) {
        out.push(RawImport::Include(c[1].to_string()));
    }
    for c in C_SYS_INCLUDE.captures_iter(content) {
        out.push(RawImport::SysInclude(c[1].to_string()));
    }
}

fn is_c_header(rel: &str) -> bool {
    matches!(
        rel.rsplit('.').next(),
        Some("h" | "hpp" | "hh" | "hxx" | "inl" | "ipp" | "tpp")
    )
}

/// Which implementation file each header belongs to.
#[derive(Default)]
pub(super) struct Sources {
    /// Implementation files, without the extension.
    ids: HashSet<String>,
    by_stem: HashMap<String, Vec<String>>,
}

impl Sources {
    pub(super) fn new(files: &[GraphFile]) -> Self {
        let mut sources = Self::default();
        for f in files {
            if matches!(f.lang, Lang::C | Lang::Cpp | Lang::ObjectiveC) && !is_c_header(f.rel) {
                let id = strip_ext(f.rel).to_string();
                sources
                    .by_stem
                    .entry(file_name(&id).to_string())
                    .or_default()
                    .push(id.clone());
                sources.ids.insert(id);
            }
        }
        sources
    }

    pub(super) fn unit_id(&self, rel: &str) -> String {
        let own = strip_ext(rel).to_string();
        if !is_c_header(rel) || self.ids.contains(&own) {
            return own;
        }
        match self.by_stem.get(file_name(&own)) {
            Some(c) if c.len() == 1 => c[0].clone(),
            _ => own,
        }
    }
}

/// `#include "spec"`: next to the file that includes it, or anywhere in the project.
pub(super) fn resolve(index: &Index, project: &Project, from: &str, spec: &str) -> Target {
    let dir = dir_of(from);
    let beside = paths::resolve(dir, spec);
    let unit = beside
        .as_ref()
        .and_then(|path| index.file(path))
        .or_else(|| resolve_by_suffix(index, from, spec));
    if let Some(unit) = unit {
        return Target::Units(vec![unit]);
    }
    // The usual `-I` folders of a build, from the file up to the root.
    let on_disk = ancestors(dir)
        .flat_map(|dir| ["", "include", "src"].map(|sub| join(dir, sub)))
        .filter_map(|dir| paths::resolve(&dir, spec))
        .find(|path| project.exists(path));
    match on_disk {
        // `#include "table.inc"` pastes text into this very unit.
        Some(path) if Lang::from_path(Path::new(&path)).is_none() => Target::External,
        Some(path) if project.is_copied(&path) => Target::Vendored,
        Some(path) => left_out(&path),
        // `config.h` comes from `config.h.in` when the build runs: settings, not code to port.
        None if is_configured(project, dir, spec) => Target::External,
        // Found by the `-I` folders that the build gives for the copied libraries.
        None if project.has_copied(spec) => Target::Vendored,
        None if is_library(spec) => Target::External,
        None if beside.is_none() => Target::Unknown(OUTSIDE),
        None => Target::Unknown(NO_FILE),
    }
}

fn is_configured(project: &Project, dir: &str, spec: &str) -> bool {
    let name = file_name(spec);
    let stem = strip_ext(name);
    matches!(stem, "config" | "autoconf" | "version")
        || stem.ends_with("_config")
        || ancestors(dir).any(|dir| {
            [
                format!("{name}.in"),
                format!("{name}.cmake"),
                format!("{stem}.in"),
            ]
            .iter()
            .any(|template| project.exists(&join(dir, template)))
        })
}

/// Headers of the system. A project that has a `regex.h` for one platform does not replace it.
const SYSTEM: [&str; 76] = [
    "aio.h",
    "alloca.h",
    "assert.h",
    "complex.h",
    "cpio.h",
    "ctype.h",
    "direct.h",
    "dirent.h",
    "dlfcn.h",
    "elf.h",
    "endian.h",
    "err.h",
    "errno.h",
    "fcntl.h",
    "features.h",
    "fenv.h",
    "float.h",
    "fnmatch.h",
    "ftw.h",
    "getopt.h",
    "glob.h",
    "grp.h",
    "iconv.h",
    "ifaddrs.h",
    "inttypes.h",
    "io.h",
    "iso646.h",
    "langinfo.h",
    "libgen.h",
    "limits.h",
    "link.h",
    "locale.h",
    "malloc.h",
    "math.h",
    "mqueue.h",
    "netdb.h",
    "nl_types.h",
    "poll.h",
    "process.h",
    "pthread.h",
    "pwd.h",
    "regex.h",
    "sched.h",
    "search.h",
    "semaphore.h",
    "setjmp.h",
    "signal.h",
    "spawn.h",
    "stdalign.h",
    "stdarg.h",
    "stdatomic.h",
    "stdbool.h",
    "stddef.h",
    "stdint.h",
    "stdio.h",
    "stdlib.h",
    "stdnoreturn.h",
    "string.h",
    "strings.h",
    "syslog.h",
    "tar.h",
    "termios.h",
    "tgmath.h",
    "threads.h",
    "time.h",
    "uchar.h",
    "ucontext.h",
    "unistd.h",
    "utime.h",
    "utmpx.h",
    "wait.h",
    "wchar.h",
    "wctype.h",
    "windows.h",
    "winsock2.h",
    "wordexp.h",
];

/// Libraries are also included with quotes: `"zlib.h"`.
fn is_library(spec: &str) -> bool {
    SYSTEM.contains(&spec)
        || deps::include_keys(spec)
            .iter()
            .any(|key| cratemap::map().lookup("c", key).is_some())
}

/// `#include <spec>`: how most C++ libraries, and builds with `-I`, include their own headers.
pub(super) fn resolve_angle(index: &Index, from: &str, spec: &str) -> Target {
    if SYSTEM.contains(&spec) {
        return Target::External;
    }
    resolve_by_suffix(index, from, spec).into()
}

/// The file whose path ends with `spec`, and the closest one to `from` when there are several.
fn resolve_by_suffix(index: &Index, from: &str, spec: &str) -> Option<usize> {
    // `../util/x.h` that is not next to the file is `util/x.h` for some `-I` folder.
    let spec = spec.trim_start_matches("./").trim_start_matches("../");
    let suffix = format!("/{spec}");
    let path = index
        .files_named(file_name(spec))
        .iter()
        .filter(|p| p.as_str() == spec || p.ends_with(&suffix))
        .max_by_key(|p| common_prefix_len(p, from))?;
    index.file(path)
}
