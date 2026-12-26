---
name: other-languages-to-rust
description: Migrate code from C#/.NET, Ruby, PHP, Elixir/Erlang, Swift/Objective-C, Dart/Flutter, Lua, R, Fortran, Zig, Perl, shell scripts, COBOL and other languages to Rust - the binding tool for each runtime (csbindgen, magnus/rb-sys, ext-php-rs, rustler, UniFFI/swift-bridge, flutter_rust_bridge, mlua, extendr, iso_c_binding), when to use a process boundary instead, and language-specific behaviour traps. Use when the source language is not C, C++, Python, JS/TS, Go, Java, Kotlin or Scala, or when cargo riir recommends the other-languages-to-rust skill.
license: MIT
metadata:
  version: "0.11.0"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# Other languages → Rust

Same process as `rewrite-it-in-rust` (measure → plan waves → port leaf-first → prove parity → clean up).
What changes per language is the **bridge** that lets old and new code coexist. When no good bridge
exists, use a **process boundary**: same CLI contract (verify with `cargo riir diff`) or an HTTP/gRPC
service behind a router. Binding crates evolve quickly — scaffold with each tool's generator and
follow its current docs rather than copying old snippets.

## Bridge per language

| Language | In-process bridge | Notes |
|---|---|---|
| **C#, F#, VB.NET** | Rust `cdylib` + C ABI; `csbindgen` generates the C# `DllImport` declarations from `build.rs` | Keep the managed API as a facade; marshal spans/byte arrays, not object graphs. Unity uses the same approach |
| **Ruby** | `magnus` + `rb-sys` (`bundle gem --ext=rust my_gem` scaffolds it) | Release the GVL for long work; ship precompiled gems with `rb-sys-dock`/`oxidize-rb` actions |
| **PHP** | `ext-php-rs` (build a PHP extension in Rust) | Alternatively PHP FFI (`FFI::cdef`) over a C ABI `cdylib` for simple functions |
| **Elixir / Erlang** | `rustler` NIFs (`mix rustler.new`) | NIFs must return quickly (≈1 ms); mark long work `#[rustler::nif(schedule = "DirtyCpu")]` or use a Port. Rustler turns panics into Elixir exceptions, but a segfault or abort in a NIF kills the whole VM; return `Result` for expected errors |
| **Swift / Objective-C** | `uniffi` (Swift + Kotlin from one crate) or `swift-bridge`; `objc2` to call Apple APIs from Rust | Build an XCFramework per architecture |
| **Dart / Flutter** | `flutter_rust_bridge` | Generates Dart bindings, async by default |
| **Lua** (incl. game scripting) | `mlua` (embed Lua in Rust, or build Lua modules) | Often keep Lua for scripting, move the engine to Rust |
| **R** | `extendr` (`rextendr` package scaffolds it) | CRAN has specific rules for Rust packages (vendored crates, offline builds) |
| **Fortran** | `bind(c)` + `iso_c_binding` on the Fortran side, plain `extern "C"` in Rust | Column-major arrays and 1-based indexing; pass dimensions explicitly; `ndarray` with Fortran layout |
| **Zig** | C ABI both ways (`export fn` / `extern fn`) | Zig can also compile the C parts while you migrate |
| **Clojure / Groovy** | JNI or Java's FFM API, as in `java-kotlin-to-rust` | Or a service boundary |
| **Julia / Nim / Crystal** | C ABI `cdylib`: `ccall` (Julia), `importc` (Nim), `lib` (Crystal) | Kernels and parsers first |
| **Perl** | `FFI::Platypus` over a C ABI `cdylib` | Or a process boundary |
| **Tcl** | Process boundary, or a C ABI `cdylib` that Tcl loads with `load` | Often the test suite of a C program: keep it as the oracle and run it against the port |
| **Haskell / OCaml** | C ABI (`foreign import ccall` / `ctypes`); `ocaml-rs` for OCaml | Pure functional code ports cleanly to Rust enums + iterators |
| **Delphi / Pascal / VB6** | C ABI `cdylib` (`extern "system"`: stdcall on 32-bit Windows, C elsewhere) | Keep the UI, move logic first |
| **Shell scripts** | — (rewrite as a CLI) | `clap`, `std::process::Command`, `xshell`/`duct`, `walkdir`, `glob`, `anyhow` |
| **COBOL / mainframe** | Process boundary (batch jobs, files, MQ) | See traps below; budget most time for data formats |

## Language-specific traps

- **C#:** `decimal` (128-bit decimal) → `rust_decimal`; `string` is UTF-16; LINQ deferred execution;
  `DateTime.Kind`; `async void`; struct vs class copy semantics; `IDisposable` → `Drop`.
- **Ruby:** everything is an object and open to monkeypatching — find runtime-defined methods first;
  `Integer` is arbitrary precision and its `/` and `%` floor (`-7 / 2 == -4`); blocks/procs → closures; symbols → enums or `&'static str`;
  Rails conventions (callbacks, implicit queries) hide behaviour — port with request-level tests.
- **PHP:** loose comparisons (`==`, `"1e3" == "1000"`), arrays that are both lists and ordered maps
  (→ `Vec` or `IndexMap`), `/` (an int when the division is exact, a float otherwise) vs `intdiv`, integer
  overflow to float, `json_encode` escaping `/` and non-ASCII characters, and printing `42.0`
  as `42`, by default.
- **Elixir/Erlang:** processes/supervisors → keep them; move CPU-bound or parsing code to NIFs.
  Pattern matching on binaries → `nom`/`winnow`; immutable data → owned values, clone-on-write.
- **Swift:** value-type semantics for structs/arrays (copy-on-write), ARC → ownership/`Arc`;
  `String` grapheme-cluster counting (`unicode-segmentation`).
- **Lua:** 1-based tables mixing array/hash parts, `nil` holes ending `#t`, numbers are f64 (Lua ≤5.2)
  or int/float subtypes (5.3+).
- **R:** vectors are 1-based, `NA` everywhere (→ `Option`), recycling rules, copy-on-modify.
- **Fortran:** default `REAL` precision, implicit typing (`IMPLICIT NONE` missing), array bounds not
  checked, column-major order; numeric results must be compared with justified tolerances.
- **Shell:** word splitting and globbing rules, `set -e` semantics, exit codes of pipelines, locale
  (`sort` order!) and environment inheritance — encode each explicitly; `cargo riir diff` the scripts.
- **COBOL:** fixed-point `PIC 9(n)V99` and `COMP-3` (packed decimal) → `rust_decimal` or integers in
  cents, never `f64`; rounding (`ROUNDED`) and truncation on `MOVE` to smaller fields; EBCDIC
  encodings and fixed-width record layouts (copybooks) → explicit codecs and parsers with golden files;
  batch restart/checkpoint semantics. Parity testing on real (masked) production files is mandatory.

## Generic recipe when nothing fits

1. Build the Rust code as a `cdylib` with a C ABI (`rust-ffi-boundary`) — almost every runtime can call C.
2. If even that is awkward, make it a CLI or service and talk over stdin/stdout, files, HTTP or gRPC.
3. Put both implementations behind the same contract tests and switch with a flag.
