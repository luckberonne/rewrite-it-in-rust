//! What the scan did not count, so that nobody takes a verdict for more than it covers.
//!
//! A language this tool does not know used to be invisible: a C library with half a million
//! lines of tests in one of those looked untested.

use crate::ui::thousands;
use serde::Serialize;
use std::collections::BTreeMap;
use std::io::Read;
use std::path::{Path, PathBuf};

/// Text files with an extension that no supported language uses.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Uncounted {
    pub extension: String,
    pub files: usize,
    pub bytes: u64,
}

/// A source file, going by its name, that could not be read as one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Skipped {
    pub file: String,
    pub reason: String,
}

/// Not code whatever project they are in: prose, data, configuration, build files, media.
const NOT_CODE: &[&str] = &[
    // Prose and pages.
    "md",
    "mdx",
    "markdown",
    "rst",
    "txt",
    "text",
    "adoc",
    "asciidoc",
    "asc",
    "org",
    "tex",
    "texi",
    "bib",
    "rtf",
    "pdf",
    "ps",
    "doc",
    "docx",
    "odt",
    "html",
    "htm",
    "xhtml",
    "1",
    "2",
    "3",
    "4",
    "5",
    "6",
    "7",
    "8",
    "9",
    "man",
    "eml",
    "ics",
    // Style and pictures.
    "css",
    "scss",
    "sass",
    "less",
    "svg",
    "png",
    "jpg",
    "jpeg",
    "gif",
    "ico",
    "icns",
    "bmp",
    "webp",
    "avif",
    "heic",
    "tif",
    "tiff",
    "psd",
    "ai",
    "eps",
    "xcf",
    "drawio",
    "ttf",
    "otf",
    "eot",
    "woff",
    "woff2",
    "mp3",
    "mp4",
    "wav",
    "ogg",
    "webm",
    "mov",
    "avi",
    "flac",
    // Data and what tests compare with.
    "json",
    "json5",
    "jsonc",
    "jsonl",
    "ndjson",
    "geojson",
    "yaml",
    "yml",
    "xml",
    "xsd",
    "dtd",
    "csv",
    "tsv",
    "dat",
    "db",
    "sqlite",
    "parquet",
    "arrow",
    "avro",
    "npy",
    "npz",
    "pb",
    "hex",
    "po",
    "pot",
    "mo",
    "strings",
    "resx",
    "xlf",
    "xliff",
    "map",
    "log",
    "snap",
    "golden",
    "out",
    "expect",
    "expected",
    "exp",
    "err",
    "ref",
    "stdout",
    "stderr",
    "sample",
    "diff",
    "patch",
    "orig",
    "rej",
    "rsp",
    "vectors",
    "input",
    "output",
    // Keys, sums and archives.
    "pem",
    "crt",
    "cer",
    "der",
    "crl",
    "csr",
    "key",
    "pub",
    "p12",
    "pfx",
    "jks",
    "sig",
    "md5",
    "sha1",
    "sha256",
    "sha512",
    "sum",
    "zip",
    "gz",
    "bz2",
    "xz",
    "zst",
    "lz",
    "lz4",
    "tar",
    "tgz",
    "7z",
    "rar",
    "jar",
    "war",
    "whl",
    "nupkg",
    "deb",
    "rpm",
    // Configuration and build files.
    "toml",
    "ini",
    "cfg",
    "conf",
    "config",
    "properties",
    "env",
    "lock",
    "plist",
    "desktop",
    "service",
    "editorconfig",
    "am",
    "ac",
    "mk",
    "mak",
    "cmake",
    "gradle",
    "sbt",
    "bzl",
    "bazel",
    "build",
    "gn",
    "gni",
    "pro",
    "pri",
    "props",
    "targets",
    "csproj",
    "fsproj",
    "vbproj",
    "sln",
    "slnx",
    "vcxproj",
    "filters",
    "xcconfig",
    "pbxproj",
    "podspec",
    "gemspec",
    "cabal",
    "opam",
    "nuspec",
    "wrap",
    "pc",
    "spec",
    "mod",
    "work",
    "pom",
    "mdo",
    "rc",
    "ld",
    "lds",
    "def",
    // Compiled.
    "class",
    "o",
    "a",
    "so",
    "dll",
    "dylib",
    "exe",
    "wasm",
    "bin",
    "pyc",
    "ui",
    "xib",
    "storyboard",
];

/// Below this share of the code that was counted, in percent of the bytes, an extension is noise.
const MIN_SHARE: u64 = 1;

/// Files of one unknown extension.
#[derive(Default)]
struct Group {
    files: usize,
    bytes: u64,
    /// A few of them, to see whether they are text.
    samples: Vec<PathBuf>,
}

#[derive(Default)]
pub(super) struct Unknown(BTreeMap<String, Group>);

/// The extension worth reporting for a file that no language claims.
pub(super) fn unknown_extension(path: &Path) -> Option<String> {
    let extension = path.extension()?.to_str()?.to_ascii_lowercase();
    // `types.d.ts` and `jquery.min.js` are left out on purpose.
    let known = crate::lang::Lang::from_extension(&extension).is_some();
    (!known && !NOT_CODE.contains(&extension.as_str())).then_some(extension)
}

impl Unknown {
    pub(super) fn add(&mut self, extension: String, path: PathBuf, bytes: u64) {
        let group = self.0.entry(extension).or_default();
        group.files += 1;
        group.bytes += bytes;
        if group.samples.len() < 3 && bytes > 0 {
            group.samples.push(path);
        }
    }

    /// The extensions that matter next to `counted` bytes of code, biggest first.
    pub(super) fn report(self, counted: u64) -> Vec<Uncounted> {
        let mut out: Vec<Uncounted> = self
            .0
            .into_iter()
            .filter(|(_, g)| g.bytes > 0 && g.bytes * 100 >= counted * MIN_SHARE)
            .filter(|(_, g)| g.samples.iter().all(|p| is_text(p)))
            .map(|(extension, g)| Uncounted {
                extension,
                files: g.files,
                bytes: g.bytes,
            })
            .collect();
        out.sort_by(|a, b| b.bytes.cmp(&a.bytes).then(a.extension.cmp(&b.extension)));
        out
    }
}

fn is_text(path: &Path) -> bool {
    let mut start = Vec::new();
    let read = std::fs::File::open(path).and_then(|f| f.take(1024).read_to_end(&mut start));
    read.is_ok() && !start.contains(&0)
}

fn size(bytes: u64) -> String {
    match bytes {
        0..1_000_000 => format!("{} kB", bytes.div_ceil(1000)),
        _ => format!("{}.{} MB", bytes / 1_000_000, bytes % 1_000_000 / 100_000),
    }
}

/// `1,573 .test files (18.2 MB), 12 .m4 files (40 kB)`
pub fn describe(uncounted: &[Uncounted]) -> String {
    const SHOWN: usize = 6;
    let mut parts: Vec<String> = uncounted
        .iter()
        .take(SHOWN)
        .map(|u| {
            let plural = if u.files == 1 { "" } else { "s" };
            let files = thousands(u.files);
            format!("{files} .{} file{plural} ({})", u.extension, size(u.bytes))
        })
        .collect();
    if uncounted.len() > SHOWN {
        parts.push(format!("{} more kinds", uncounted.len() - SHOWN));
    }
    parts.join(", ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_and_plurals() {
        let one = |extension: &str, files, bytes| Uncounted {
            extension: extension.to_string(),
            files,
            bytes,
        };
        assert_eq!(
            describe(&[one("test", 1573, 18_260_000), one("m4", 1, 1)]),
            "1,573 .test files (18.2 MB), 1 .m4 file (1 kB)"
        );
        let many: Vec<Uncounted> = (0..8).map(|_| one("x", 2, 10)).collect();
        assert!(describe(&many).ends_with(", 2 more kinds"));
    }
}
