//! What a file is for, going by its path and its first lines: product, tooling, docs, build
//! configuration or something a generator wrote.

use crate::lang::{self, Lang};
use regex::Regex;
use std::path::Path;
use std::sync::LazyLock;

/// Directories that are almost always vendored or generated.
const SKIP_DIRS: &[&str] = &[
    "node_modules",
    "target",
    "vendor",
    "third_party",
    "third-party",
    "thirdparty",
    "external",
    "venv",
    "__pycache__",
    "dist",
    "build",
    "out",
    "obj",
    "Pods",
    "site-packages",
    "bower_components",
    "coverage",
    "_build",
    "cmake-build-debug",
    "cmake-build-release",
];

/// Names in `SKIP_DIRS` that real source packages also use.
const AMBIGUOUS_SKIP_DIRS: &[&str] = &["build", "out", "obj", "dist", "coverage", "external"];

/// Is this directory build output or vendored code, going by its name and contents?
pub(super) fn is_skipped_dir(path: &Path, name: &str, root: &Path) -> bool {
    if !SKIP_DIRS.contains(&name) {
        return false;
    }
    // A Java or Kotlin package called `target` or `vendor` is not build output.
    let in_package = path.strip_prefix(root).is_ok_and(|rel| {
        let file = format!("{}/_", rel.to_string_lossy().replace('\\', "/"));
        lang::layout_depth(&file) + 1 < file.split('/').count()
    });
    if in_package {
        return false;
    }
    // A Python package, or anything below `src/`, is source code whatever it is called,
    // unless it is the output folder of the JavaScript package next to it.
    let beside_package_json = path
        .parent()
        .is_some_and(|p| p.join("package.json").exists());
    let is_source = AMBIGUOUS_SKIP_DIRS.contains(&name)
        && (path.join("__init__.py").exists()
            || !beside_package_json
                && path
                    .strip_prefix(root)
                    .is_ok_and(|rel| rel.components().any(|c| c.as_os_str() == "src")));
    !is_source
}

/// Manifests here describe docs, examples, tests or internal tooling, not the product.
pub(super) fn is_tooling_manifest(rel: &str) -> bool {
    let tooling_dir = rel.rsplit_once('/').is_some_and(|(dir, _)| {
        dir.split('/').any(|s| {
            matches!(s, "hack" | "tools" | "scripts" | "vendor-bin")
                || GRADLE_BUILD_DIRS.contains(&s)
        })
    });
    // `utils/` is often product code, but a requirements file in it is for a helper, and so is
    // one kept with the build or CI files.
    let helper_requirements = rel.ends_with(".txt")
        && rel.rsplit_once('/').is_some_and(|(dir, _)| {
            dir.split('/')
                .any(|s| matches!(s, "utils" | "cmake" | "ci" | ".ci"))
        });
    tooling_dir || helper_requirements || is_aux_path(rel) || lang::is_test_path(rel)
}

/// The website or playground of a project, next to the program itself.
pub(super) fn is_site_manifest(rel: &str) -> bool {
    rel.starts_with("website/") || rel.starts_with("playground/")
}

/// Code that is in the repository to help with it: scripts, tools, the website, an example app.
/// It stays in the plan, but it is no place to start. `tools/` or `scripts/` deeper down is often
/// part of the program, so only the top-level ones count.
pub(super) fn is_helper_file(rel: &str) -> bool {
    let dirs: Vec<&str> = rel.split('/').take(lang::layout_depth(rel)).collect();
    matches!(
        dirs.first(),
        Some(&("scripts" | "tools" | "hack" | "ci" | "cmake" | "website" | "playground"))
    ) || matches!(dirs.first(), Some(&("yard" | "typecheck"))) && rel.ends_with(".rb")
        // Ruby keeps the extensions of its documentation and its type checks there.
        || dirs.iter().any(|d| {
        ["_example", "-example", "_examples", "-examples"]
            .iter()
            .any(|e| d.ends_with(e))
    })
        // Java documentation and module declarations: nothing in them to port.
        || rel.ends_with("package-info.java")
        || rel.ends_with("module-info.java")
}

/// More than any program, even all of SQLite in one file: past this it is data in disguise.
pub(super) const MAX_FILE_BYTES: u64 = 64_000_000;

/// Files from this size on are named in the report: one of them can outweigh the rest.
pub(super) const LARGE_FILE_BYTES: u64 = 1_500_000;

/// Docs, examples and demos are not part of the product: keep them out of the port order.
const AUX_DIRS: &[&str] = &[
    "docs",
    "doc",
    "docs_src",
    "examples",
    "example",
    "samples",
    "sample",
    "demo",
    "demos",
    "benchmarks",
    "benchmark",
    "bench",
    "__benchmarks__",
    "fixtures",
    "fuzz",
    "fuzzing",
];

/// Where Gradle projects keep the code of the build itself.
const GRADLE_BUILD_DIRS: &[&str] = &["buildSrc", "build-logic"];

/// Is this the build's own code, whatever language it is written in?
pub(super) fn is_build_file(rel: &str) -> bool {
    let (dir, file) = rel.rsplit_once('/').unwrap_or(("", rel));
    matches!(
        file,
        "setup.py" | "conanfile.py" | "noxfile.py" | "gulpfile.js" | "Gruntfile.js"
    ) || file.ends_with(".gradle")
        || file.ends_with(".gradle.kts")
        || (dir == "project" && file.ends_with(".scala"))
        || dir.split('/').any(|s| GRADLE_BUILD_DIRS.contains(&s))
}

/// Build scripts and tool configuration: part of the project, but nothing to port.
pub(super) fn is_build_config(root: &Path, rel: &str) -> bool {
    if is_build_file(rel) {
        return true;
    }
    let (dir, file) = rel.rsplit_once('/').unwrap_or(("", rel));
    // `vite.config.ts` next to package.json, not `src/app/app.config.ts`.
    let tool_config = [
        ".config.js",
        ".config.ts",
        ".config.mjs",
        ".config.cjs",
        ".config.mts",
    ]
    .iter()
    .any(|e| file.ends_with(e));
    tool_config
        && (!dir.split('/').any(|s| s == "src") || root.join(dir).join("package.json").exists())
}

/// Scripts that Gradle, Maven and Automake copy into a project.
fn is_copied_script(file: &str, content: &str) -> bool {
    match file {
        "gradlew" | "mvnw" => true,
        "install-sh" | "missing" | "depcomp" | "compile" | "py-compile" | "test-driver"
        | "ylwrap" | "mkinstalldirs" | "mdate-sh" => {
            content.contains("utomake") || content.contains("X11R5")
        }
        _ => false,
    }
}

/// How generators introduce themselves, next to "do not edit".
const GENERATED: &[&str] = &[
    "generated by",
    "generated from",
    "generated automatically",
    "automatically generated",
    "code generated",
];

/// Generators that sign their output without asking to leave it alone.
const SIGNATURES: &[&str] = &[
    "<auto-generated",
    "@generated",
    "made by gnu bison",
    "scanner generated by flex",
    "generated by gnu autoconf",
    "generated by cython",
    "generated by re2c",
    "code produced by gperf",
];

/// `This file was automatically generated by SWIG`, `Generated from arabic.sbl by Snowball`: at
/// the start of a comment line, since prose about generated things says it halfway through.
static GENERATED_LINE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"^\W*(this file (was|is) )?(auto(matically |-)?generated by|generated from \S+ by) ",
    )
    .unwrap()
});

/// No licence is longer, and a file of nothing but comments should not be read to its end.
const MAX_HEADER: usize = 150;

/// The comments a file starts with, in lower case: all of them up to the first line of code, and
/// at least the ones in the first ten lines. A licence often comes before "Code generated".
pub(super) fn header_comments(content: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut in_block = false;
    let mut code = false;
    for (number, line) in content.lines().take(MAX_HEADER).enumerate() {
        if code && number >= 10 {
            break;
        }
        let line = line.trim();
        let opens = line.starts_with("/*") || line.starts_with("<!--");
        let comment =
            in_block || opens || ["//", "#", "*", "--"].iter().any(|c| line.starts_with(c));
        if comment {
            in_block = (in_block || opens) && !line.contains("*/") && !line.contains("-->");
            // Flex writes a few `#define` lines first; an `#include` starts the code proper.
            code |= line.starts_with("#include") || line.starts_with("#import");
            out.push(line.to_ascii_lowercase());
        } else {
            code |= !line.is_empty();
        }
    }
    out
}

/// Code written by a generator: rewrite the generator's input, not its output.
pub(super) fn is_generated(rel: &str, content: &str) -> bool {
    let file = rel.rsplit('/').next().unwrap_or(rel);
    if [
        ".Designer.cs",
        ".g.cs",
        ".g.i.cs",
        "ModelSnapshot.cs",
        ".pb.go",
        ".pb.cc",
        ".pb.h",
        "_pb2.py",
        "_pb2_grpc.py",
        ".g.dart",
        ".min.js",
    ]
    .iter()
    .any(|suffix| file.ends_with(suffix))
        || is_copied_script(file, content)
    {
        return true;
    }
    let header = header_comments(content);
    let says = |marker: &str| header.iter().any(|line| line.contains(marker));
    SIGNATURES.iter().any(|marker| says(marker))
        || header.iter().any(|line| GENERATED_LINE.is_match(line))
        // "Code generated by protoc… DO NOT EDIT", "Generated by orval. Do not edit".
        || says("do not edit") && GENERATED.iter().any(|marker| says(marker))
        // Bindings to a Rust crate: the crate is the source.
        || ["cbindgen", "napi-rs", "uniffi"]
            .iter()
            .any(|tool| header.iter().any(|l| l.contains("generated") && l.contains(tool)))
        // Its parsers did not always say where they come from.
        || (file == "parser.c" && says("\"tree_sitter/parser.h\""))
}

/// What a parser generator reads. The grammar next to a generated file is what there is to port.
const GRAMMARS: &[&str] = &[
    "y", "yy", "ypp", "l", "ll", "lex", "re", "rl", "g4", "sbl", "gperf",
];

pub(super) fn is_grammar(extension: &str) -> bool {
    GRAMMARS.contains(&extension)
}

/// Syntax a C compiler would reject, at the start of a line.
pub(super) static CPP_ONLY: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?m)^\s*(?:namespace\s+[\w:]*\s*\{|template\s*<|class\s+\w+[^;\n]*$|(?:public|private|protected):)",
    )
    .unwrap()
});

fn is_shader(content: &str) -> bool {
    [
        "#version",
        "gl_FragColor",
        "gl_Position",
        "precision mediump",
        "precision highp",
    ]
    .iter()
    .any(|marker| content.contains(marker))
}

/// `exec wish "$0"` in the first lines: a Tcl program that starts as a shell script.
static TCL_IN_SHELL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"\A(?:[^\n]*\n){0,20}?\s*exec\s+(?:\S*/)?(?:wish|tclsh)\b").unwrap()
});

/// `.test` files are Tcl in SQLite and Redis, and something else in most other places.
static TCL_TEST: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?m)^\s*(?:proc\s+[\w:]+\s+\{|set\s+\w+\s+\[|source\s+[$\[]|package\s+require\s)")
        .unwrap()
});

pub(super) fn is_tcl(content: &str) -> bool {
    TCL_TEST.is_match(content)
}

/// The language of a file whose name suggests `lang`, going by what is in it. `None` when it is
/// another format that shares the extension.
pub(super) fn actual_language(lang: Lang, content: &str) -> Option<Lang> {
    match lang {
        // `.fs` is also what people call fragment shaders.
        Lang::FSharp => (!is_shader(content)).then_some(lang),
        Lang::TypeScript => (!is_qt_translation(content)).then_some(lang),
        Lang::Shell if TCL_IN_SHELL.is_match(content) => Some(Lang::Tcl),
        _ => Some(lang),
    }
}

/// Qt Linguist translations share the `.ts` extension with TypeScript; they are XML.
fn is_qt_translation(content: &str) -> bool {
    let t = content.trim_start();
    t.starts_with("<?xml")
        || t.starts_with("<!DOCTYPE TS")
        || t.starts_with("<TS ")
        || t.starts_with("<TS>")
}

pub(super) fn is_aux_path(rel: &str) -> bool {
    let mut segments: Vec<&str> = rel.split('/').collect();
    segments.pop();
    segments
        .iter()
        .take(lang::layout_depth(rel))
        .any(|s| is_aux_dir(s))
}

pub(super) fn is_aux_dir(name: &str) -> bool {
    AUX_DIRS.contains(&name.to_ascii_lowercase().as_str())
}
