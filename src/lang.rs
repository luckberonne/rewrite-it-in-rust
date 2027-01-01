//! Source languages, how to recognise them and how each one usually meets Rust.

use serde::Serialize;
use std::path::Path;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize)]
pub enum Lang {
    C,
    Cpp,
    ObjectiveC,
    Python,
    JavaScript,
    TypeScript,
    Go,
    Java,
    Kotlin,
    Scala,
    CSharp,
    Ruby,
    Php,
    Swift,
    Elixir,
    Erlang,
    Lua,
    Shell,
    Fortran,
    R,
    Dart,
    Perl,
    Tcl,
    Cobol,
    Zig,
    Pascal,
    Haskell,
    OCaml,
    Clojure,
    FSharp,
    VisualBasic,
    Crystal,
    Nim,
    Julia,
    Groovy,
    Rust,
}

/// Broad buckets used by the verdict.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Family {
    /// No memory safety by default: the classic RIIR case.
    MemoryUnsafe,
    /// Memory-safe and compiled/JIT-fast already.
    ManagedFast,
    /// Dynamic / interpreted.
    Dynamic,
    /// Shell scripts.
    Script,
    /// Fortran, COBOL.
    Legacy,
    Rust,
}

/// How a language typically coexists with Rust during a migration.
pub struct Interop {
    pub strategy: &'static str,
    pub tools: &'static [&'static str],
    pub skill: &'static str,
}

impl Lang {
    pub const ALL: [Lang; 36] = [
        Lang::C,
        Lang::Cpp,
        Lang::ObjectiveC,
        Lang::Python,
        Lang::JavaScript,
        Lang::TypeScript,
        Lang::Go,
        Lang::Java,
        Lang::Kotlin,
        Lang::Scala,
        Lang::CSharp,
        Lang::Ruby,
        Lang::Php,
        Lang::Swift,
        Lang::Elixir,
        Lang::Erlang,
        Lang::Lua,
        Lang::Shell,
        Lang::Fortran,
        Lang::R,
        Lang::Dart,
        Lang::Perl,
        Lang::Tcl,
        Lang::Cobol,
        Lang::Zig,
        Lang::Pascal,
        Lang::Haskell,
        Lang::OCaml,
        Lang::Clojure,
        Lang::FSharp,
        Lang::VisualBasic,
        Lang::Crystal,
        Lang::Nim,
        Lang::Julia,
        Lang::Groovy,
        Lang::Rust,
    ];

    /// Detect the language of a file from its name. `None` for non-source files.
    pub fn from_path(path: &Path) -> Option<Lang> {
        let name = path.file_name()?.to_str()?;
        if name.ends_with(".d.ts") || name.ends_with(".min.js") {
            return None;
        }
        // Perl keeps its tests in `t/*.t`.
        let ext = path.extension()?.to_str()?;
        let in_t = || {
            path.parent()
                .is_some_and(|d| d.components().any(|c| c.as_os_str() == "t"))
        };
        if ext == "t" && in_t() {
            return Some(Lang::Perl);
        }
        Lang::from_extension(ext)
    }

    /// The language that uses this extension, whatever file has it.
    pub fn from_extension(ext: &str) -> Option<Lang> {
        Some(match ext {
            "c" | "h" => Lang::C,
            "cc" | "cpp" | "cxx" | "c++" | "hpp" | "hh" | "hxx" | "ipp" | "tpp" | "inl" => {
                Lang::Cpp
            }
            "m" | "mm" => Lang::ObjectiveC,
            "py" | "pyx" | "pyw" => Lang::Python,
            "js" | "mjs" | "cjs" | "jsx" | "vue" | "svelte" => Lang::JavaScript,
            "ts" | "tsx" | "mts" | "cts" => Lang::TypeScript,
            "go" => Lang::Go,
            "java" => Lang::Java,
            "kt" | "kts" => Lang::Kotlin,
            "scala" | "sc" => Lang::Scala,
            "cs" => Lang::CSharp,
            "rb" | "rake" => Lang::Ruby,
            "php" => Lang::Php,
            "swift" => Lang::Swift,
            "ex" | "exs" => Lang::Elixir,
            "erl" | "hrl" => Lang::Erlang,
            "lua" => Lang::Lua,
            "sh" | "bash" | "zsh" | "ksh" => Lang::Shell,
            "f" | "for" | "f77" | "f90" | "f95" | "f03" | "f08" => Lang::Fortran,
            "r" | "R" => Lang::R,
            "dart" => Lang::Dart,
            "pl" | "pm" | "perl" => Lang::Perl,
            "tcl" => Lang::Tcl,
            "cob" | "cbl" | "cpy" => Lang::Cobol,
            "zig" => Lang::Zig,
            "pas" | "dpr" => Lang::Pascal,
            "hs" | "lhs" => Lang::Haskell,
            "ml" | "mli" => Lang::OCaml,
            "clj" | "cljs" | "cljc" => Lang::Clojure,
            "fs" | "fsx" => Lang::FSharp,
            "vb" => Lang::VisualBasic,
            "cr" => Lang::Crystal,
            "nim" => Lang::Nim,
            "jl" => Lang::Julia,
            "groovy" => Lang::Groovy,
            "rs" => Lang::Rust,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Lang::C => "C",
            Lang::Cpp => "C++",
            Lang::ObjectiveC => "Objective-C",
            Lang::Python => "Python",
            Lang::JavaScript => "JavaScript",
            Lang::TypeScript => "TypeScript",
            Lang::Go => "Go",
            Lang::Java => "Java",
            Lang::Kotlin => "Kotlin",
            Lang::Scala => "Scala",
            Lang::CSharp => "C#",
            Lang::Ruby => "Ruby",
            Lang::Php => "PHP",
            Lang::Swift => "Swift",
            Lang::Elixir => "Elixir",
            Lang::Erlang => "Erlang",
            Lang::Lua => "Lua",
            Lang::Shell => "Shell",
            Lang::Fortran => "Fortran",
            Lang::R => "R",
            Lang::Dart => "Dart",
            Lang::Perl => "Perl",
            Lang::Tcl => "Tcl",
            Lang::Cobol => "COBOL",
            Lang::Zig => "Zig",
            Lang::Pascal => "Pascal",
            Lang::Haskell => "Haskell",
            Lang::OCaml => "OCaml",
            Lang::Clojure => "Clojure",
            Lang::FSharp => "F#",
            Lang::VisualBasic => "Visual Basic",
            Lang::Crystal => "Crystal",
            Lang::Nim => "Nim",
            Lang::Julia => "Julia",
            Lang::Groovy => "Groovy",
            Lang::Rust => "Rust",
        }
    }

    pub fn family(self) -> Family {
        match self {
            Lang::C | Lang::Cpp | Lang::ObjectiveC | Lang::Zig | Lang::Pascal => {
                Family::MemoryUnsafe
            }
            Lang::Go | Lang::Java | Lang::Kotlin | Lang::Scala | Lang::CSharp | Lang::Swift => {
                Family::ManagedFast
            }
            Lang::Haskell
            | Lang::OCaml
            | Lang::Clojure
            | Lang::FSharp
            | Lang::VisualBasic
            | Lang::Crystal
            | Lang::Nim => Family::ManagedFast,
            Lang::Shell => Family::Script,
            Lang::Fortran | Lang::Cobol => Family::Legacy,
            Lang::Rust => Family::Rust,
            _ => Family::Dynamic,
        }
    }

    /// Package ecosystem used for crate-map lookups.
    pub fn ecosystem(self) -> Option<&'static str> {
        Some(match self {
            Lang::C | Lang::Cpp | Lang::ObjectiveC => "c",
            Lang::Python => "python",
            Lang::JavaScript | Lang::TypeScript => "npm",
            Lang::Go => "go",
            Lang::Java | Lang::Kotlin | Lang::Scala => "maven",
            Lang::CSharp => "nuget",
            Lang::Ruby => "ruby",
            Lang::Php => "php",
            _ => return None,
        })
    }

    /// Prefixes that mark a whole line as a comment (approximate on purpose).
    pub fn comment_prefixes(self) -> &'static [&'static str] {
        match self {
            Lang::C
            | Lang::Cpp
            | Lang::ObjectiveC
            | Lang::JavaScript
            | Lang::TypeScript
            | Lang::Go
            | Lang::Java
            | Lang::Kotlin
            | Lang::Scala
            | Lang::CSharp
            | Lang::Swift
            | Lang::Dart
            | Lang::Rust
            | Lang::Php => &["//", "/*"],
            Lang::Python
            | Lang::Ruby
            | Lang::Shell
            | Lang::Perl
            | Lang::Tcl
            | Lang::R
            | Lang::Elixir => &["#"],
            Lang::Lua => &["--"],
            Lang::Erlang => &["%"],
            Lang::Fortran => &["!", "c ", "C "],
            Lang::Cobol => &["*>"],
            Lang::Zig => &["//"],
            Lang::Pascal => &["//", "{", "(*"],
            Lang::Haskell => &["--", "{-"],
            Lang::OCaml => &["(*"],
            Lang::Clojure => &[";"],
            Lang::FSharp => &["//", "(*"],
            Lang::VisualBasic => &["\'"],
            Lang::Crystal => &["#"],
            Lang::Nim => &["#"],
            Lang::Julia => &["#"],
            Lang::Groovy => &["//", "/*"],
        }
    }

    /// Whether `cargo riir` can build an internal import graph for this language.
    pub fn graph_supported(self) -> bool {
        matches!(
            self,
            Lang::C
                | Lang::Cpp
                | Lang::ObjectiveC
                | Lang::Python
                | Lang::JavaScript
                | Lang::TypeScript
                | Lang::Go
                | Lang::Java
                | Lang::Kotlin
                | Lang::Scala
                | Lang::Ruby
        )
    }

    pub fn interop(self) -> Interop {
        match self {
            Lang::C => Interop {
                strategy: "In-process FFI: replace one .c module at a time with a Rust staticlib that exports the same C ABI.",
                tools: &[
                    "bindgen",
                    "cbindgen",
                    "cc",
                    "corrosion (CMake)",
                    "c2rust (first draft only)",
                ],
                skill: "c-to-rust",
            },
            Lang::Cpp => Interop {
                strategy: "In-process FFI through a typed bridge: port leaf classes behind a cxx bridge (or a thin C ABI).",
                tools: &["cxx", "corrosion (CMake)", "cxx-qt (Qt apps)"],
                skill: "cpp-to-rust",
            },
            Lang::ObjectiveC => Interop {
                strategy: "Expose a Rust core through a C ABI or swift-bridge; port model/logic first, keep UIKit/AppKit code.",
                tools: &["cbindgen", "swift-bridge", "uniffi"],
                skill: "other-languages-to-rust",
            },
            Lang::Python => Interop {
                strategy: "Extension module: move hot or risky modules into a PyO3 crate built with maturin; Python stays the shell until the core is Rust.",
                tools: &["pyo3", "maturin", "numpy (crate, for NumPy arrays)"],
                skill: "python-to-rust",
            },
            Lang::JavaScript | Lang::TypeScript => Interop {
                strategy: "Native addon with napi-rs (Node/Bun/Deno) or WebAssembly with wasm-bindgen (browsers); services can be strangled behind HTTP.",
                tools: &["napi-rs", "wasm-bindgen", "wasm-pack"],
                skill: "js-ts-to-rust",
            },
            Lang::Go => Interop {
                strategy: "Process boundary: strangle service by service behind HTTP/gRPC; cgo makes fine-grained in-process FFI expensive.",
                tools: &["tonic", "axum", "cbindgen + cgo (libraries only)"],
                skill: "go-to-rust",
            },
            Lang::Java | Lang::Kotlin | Lang::Scala => Interop {
                strategy: "Libraries via JNI or the Java FFM API (UniFFI for Kotlin/Android); backends via a service boundary.",
                tools: &["jni", "uniffi", "Java FFM API + cbindgen"],
                skill: "java-kotlin-to-rust",
            },
            Lang::CSharp => Interop {
                strategy: "P/Invoke into a Rust cdylib (csbindgen generates the C# side), or a service boundary.",
                tools: &["csbindgen", "cbindgen"],
                skill: "other-languages-to-rust",
            },
            Lang::Ruby => Interop {
                strategy: "Native extension with magnus + rb-sys; hot paths first.",
                tools: &["magnus", "rb-sys"],
                skill: "other-languages-to-rust",
            },
            Lang::Php => Interop {
                strategy: "PHP extension with ext-php-rs, or a service boundary.",
                tools: &["ext-php-rs"],
                skill: "other-languages-to-rust",
            },
            Lang::Swift => Interop {
                strategy: "UniFFI or swift-bridge; share one Rust core across iOS and Android.",
                tools: &["uniffi", "swift-bridge"],
                skill: "other-languages-to-rust",
            },
            Lang::Elixir | Lang::Erlang => Interop {
                strategy: "NIFs with rustler (keep them short or use dirty schedulers).",
                tools: &["rustler"],
                skill: "other-languages-to-rust",
            },
            Lang::Lua => Interop {
                strategy: "Embed Lua in Rust or extend it with mlua.",
                tools: &["mlua"],
                skill: "other-languages-to-rust",
            },
            Lang::Shell => Interop {
                strategy: "Rewrite each script as a clap CLI; prove parity with `cargo riir diff` against the original script.",
                tools: &["clap", "duct", "std::process", "anyhow"],
                skill: "other-languages-to-rust",
            },
            Lang::Fortran => Interop {
                strategy: "Expose kernels with bind(C)/iso_c_binding and call them through extern \"C\"; port one kernel at a time.",
                tools: &["iso_c_binding", "cc", "ndarray"],
                skill: "other-languages-to-rust",
            },
            Lang::R => Interop {
                strategy: "R packages with a Rust core via extendr.",
                tools: &["extendr"],
                skill: "other-languages-to-rust",
            },
            Lang::Dart => Interop {
                strategy: "flutter_rust_bridge for a shared Rust core under Flutter.",
                tools: &["flutter_rust_bridge"],
                skill: "other-languages-to-rust",
            },
            Lang::Perl => Interop {
                strategy: "Process boundary, or FFI::Platypus calling a Rust cdylib.",
                tools: &["cbindgen", "FFI::Platypus"],
                skill: "other-languages-to-rust",
            },
            Lang::Tcl => Interop {
                strategy: "Process boundary, or a Rust cdylib with a C ABI that Tcl loads as an extension (`load`).",
                tools: &["cbindgen"],
                skill: "other-languages-to-rust",
            },
            Lang::Cobol => Interop {
                strategy: "Batch boundary: re-implement one job at a time and diff the output records; rust_decimal for money.",
                tools: &["cargo riir diff", "csv", "rust_decimal"],
                skill: "other-languages-to-rust",
            },
            Lang::Zig => Interop {
                strategy: "C ABI in both directions (`export fn` / `extern fn`): replace one module at a time.",
                tools: &["cbindgen", "bindgen"],
                skill: "other-languages-to-rust",
            },
            Lang::Pascal => Interop {
                strategy: "C ABI cdylib (`extern \"system\"`): keep the UI, move logic first.",
                tools: &["cbindgen"],
                skill: "other-languages-to-rust",
            },
            Lang::Haskell => Interop {
                strategy: "C ABI through `foreign import ccall`; pure functions port to enums and iterators.",
                tools: &["cbindgen"],
                skill: "other-languages-to-rust",
            },
            Lang::OCaml => Interop {
                strategy: "Stubs with ocaml-rs; port leaf modules first.",
                tools: &["ocaml-rs"],
                skill: "other-languages-to-rust",
            },
            Lang::Clojure => Interop {
                strategy: "JNI or a service boundary.",
                tools: &["jni"],
                skill: "other-languages-to-rust",
            },
            Lang::FSharp => Interop {
                strategy: "P/Invoke into a Rust cdylib, or a service boundary.",
                tools: &["csbindgen"],
                skill: "other-languages-to-rust",
            },
            Lang::VisualBasic => Interop {
                strategy: "P/Invoke into a Rust cdylib, or a service boundary.",
                tools: &["csbindgen"],
                skill: "other-languages-to-rust",
            },
            Lang::Crystal => Interop {
                strategy: "C bindings (`lib` declarations) over a Rust cdylib.",
                tools: &["cbindgen"],
                skill: "other-languages-to-rust",
            },
            Lang::Nim => Interop {
                strategy: "C ABI in both directions.",
                tools: &["cbindgen"],
                skill: "other-languages-to-rust",
            },
            Lang::Julia => Interop {
                strategy: "`ccall` into a Rust cdylib; kernels first.",
                tools: &["cbindgen"],
                skill: "other-languages-to-rust",
            },
            Lang::Groovy => Interop {
                strategy: "JNI or a service boundary.",
                tools: &["jni"],
                skill: "other-languages-to-rust",
            },
            Lang::Rust => Interop {
                strategy: "Already Rust. Run `cargo riir audit`.",
                tools: &["clippy", "miri"],
                skill: "idiomatic-rust-cleanup",
            },
        }
    }
}

/// Heuristic: is this path a test file?
/// How many leading segments of `rel` are folders of the project layout. In a Java,
/// Kotlin or Scala path the rest spell the package name (`com.example.demo`), so
/// words like `example` or `testing` there say nothing about what the folder is for.
pub fn layout_depth(rel: &str) -> usize {
    let segments: Vec<&str> = rel.split('/').collect();
    let dirs = &segments[..segments.len().saturating_sub(1)];
    let source_set = (2..dirs.len())
        .find(|&i| dirs[i - 2] == "src" && matches!(dirs[i], "java" | "kotlin" | "scala"));
    if let Some(i) = source_set {
        return i + 1;
    }
    let jvm = [".java", ".kt", ".scala"].iter().any(|e| rel.ends_with(e));
    jvm.then(|| {
        dirs.iter()
            .position(|d| matches!(*d, "com" | "org" | "net" | "io"))
    })
    .flatten()
    .unwrap_or(dirs.len())
}

pub fn is_test_path(rel: &str) -> bool {
    let lower = rel.to_ascii_lowercase();
    let mut segments: Vec<&str> = lower.split('/').collect();
    let file = segments.pop().unwrap_or("");
    if segments.iter().take(layout_depth(rel)).any(|d| {
        matches!(
            *d,
            "test"
                | "tests"
                | "testing"
                | "spec"
                | "specs"
                | "__tests__"
                | "testdata"
                | "typing_tests"
                | "e2e"
                | "benches"
        )
    }) {
        return true;
    }
    // Where the JMH plugin of Gradle keeps benchmarks.
    if segments.windows(2).any(|w| w == ["src", "jmh"]) {
        return true;
    }
    // Git and Perl (CPAN) keep their test suites in a top-level `t/` directory.
    if segments.first() == Some(&"t") {
        return true;
    }
    let stem = file.split('.').next().unwrap_or("");
    // Java/C# convention is case-sensitive: FooTest.java, but not latest.c.
    let original_stem = rel
        .rsplit('/')
        .next()
        .unwrap_or(rel)
        .split('.')
        .next()
        .unwrap_or("");
    stem.starts_with("test_")
        || stem.starts_with("test-")
        || stem.ends_with("_test")
        || stem.ends_with("_tests")
        || stem.ends_with("_spec")
        || stem.ends_with("_unittest")
        || original_stem.ends_with("Test")
        || original_stem.ends_with("Tests")
        || file.contains(".test.")
        || file.contains(".spec.")
        || stem == "conftest"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_languages() {
        assert_eq!(Lang::from_path(Path::new("a/b.c")), Some(Lang::C));
        assert_eq!(Lang::from_path(Path::new("x.hpp")), Some(Lang::Cpp));
        assert_eq!(Lang::from_path(Path::new("x.py")), Some(Lang::Python));
        assert_eq!(Lang::from_path(Path::new("x.tcl")), Some(Lang::Tcl));
        assert_eq!(Lang::from_path(Path::new("t/x.t")), Some(Lang::Perl));
        assert_eq!(Lang::from_path(Path::new("x.t")), None);
        assert_eq!(Lang::from_path(Path::new("x.d.ts")), None);
        assert_eq!(Lang::from_path(Path::new("x.min.js")), None);
        assert_eq!(Lang::from_path(Path::new("README.md")), None);
        assert_eq!(Lang::from_path(Path::new("Makefile")), None);
    }

    #[test]
    fn detects_tests() {
        assert!(is_test_path("tests/test_parser.py"));
        assert!(is_test_path("pkg/parser_test.go"));
        assert!(is_test_path("src/parser.test.ts"));
        assert!(is_test_path("src/main/java/FooTest.java"));
        assert!(is_test_path("lib/src/jmh/java/Loop.java"));
        assert!(!is_test_path("jmh/src/Loop.java"));
        assert!(is_test_path("lib/__tests__/x.js"));
        assert!(is_test_path("t/t0001-init.sh"));
        assert!(!is_test_path("src/t/x.c"));
        assert!(!is_test_path("src/parser.py"));
        assert!(!is_test_path("src/attestation.c"));
        assert!(!is_test_path("src/latest.c"));
    }
}
