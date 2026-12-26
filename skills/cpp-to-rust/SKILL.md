---
name: cpp-to-rust
description: Migrate C++ code to Rust incrementally - choosing between cxx, a C ABI shim and a process boundary, CMake integration with corrosion, mapping C++ concepts (RAII, smart pointers, templates, inheritance and virtual functions, exceptions, move semantics, STL, Boost, Qt) to Rust, and the C++ behaviours that change in a port. Use when rewriting C++ libraries, services, game or engine code, Qt apps or performance-critical modules in Rust, or when cargo riir recommends the cpp-to-rust skill.
license: MIT
metadata:
  version: "0.11.0"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# C++ → Rust

C++ has no stable ABI, so the boundary is the hard part. Keep it narrow and let a tool generate it.
Read `rewrite-it-in-rust` for the overall process and `rust-ffi-boundary` for boundary rules.

## Choose the bridge

| Tool | Use when | Notes |
|---|---|---|
| **cxx** (default) | You control both sides and can describe the boundary | Safe, typed bridge; supports `String`/`&str`, `Vec`, `Box`, `UniquePtr`, `SharedPtr`, `CxxString`, `CxxVector`, `Result` ↔ exceptions |
| **C ABI shim** (`extern "C"` + cbindgen/bindgen) | Templates/complex types, other consumers need a C API too | Write a thin `extern "C"` layer in C++; most control, most boilerplate |
| **Process boundary** | Separate services or tools | gRPC/HTTP/CLI contract, no shared ABI at all |
| **cxx-qt** | Qt/QML applications | Rust objects exposed to QML; keep the UI in QML |

`autocxx` generates cxx bindings from existing headers, but it is not a default choice: Google stopped developing it
and archived its repository in September 2026. The crate is now published from a community fork
([Choochmeque/autocxx](https://github.com/Choochmeque/autocxx)) with one maintainer: tell the user before you use it.
For a large C++ API, bridge only the functions you call, or write a shim.
[crubit](https://github.com/google/crubit) is Google's own alternative.

### cxx example

```rust
// src/lib.rs — Cargo.toml: cxx = "1" and, under [build-dependencies], cxx-build = "1"
#[cxx::bridge(namespace = "geo")]
mod ffi {
    struct Point { x: f64, y: f64 }          // shared struct, same layout on both sides

    extern "Rust" {
        fn area(points: &[Point]) -> f64;     // Rust function callable from C++
    }

    unsafe extern "C++" {
        include!("geo/legacy.h");
        type Index;                            // opaque C++ type
        fn make_index() -> UniquePtr<Index>;
        fn nearest(self: &Index, p: &Point) -> Result<usize>;  // C++ exception → Err
    }
}

fn area(points: &[ffi::Point]) -> f64 { /* port of the C++ algorithm */ 0.0 }
```

```rust
// build.rs
fn main() {
    cxx_build::bridge("src/lib.rs")
        .file("cpp/legacy.cc")
        .include("include")
        .std("c++17")
        .compile("geo-bridge");
    println!("cargo:rerun-if-changed=cpp/legacy.cc");
    println!("cargo:rerun-if-changed=include/geo/legacy.h");
}
```

C++ includes the generated `rust/cxx.h` and `<crate>/src/lib.rs.h` headers. In CMake projects use
`corrosion` so CMake keeps building the C++ and links the Rust crate: `corrosion_import_crate`, then
`corrosion_add_cxxbridge(geo_cxx CRATE geo_bridge FILES lib.rs)`, which makes a target to link and the header
`geo_cxx/lib.h`.

## Concept map

| C++ | Rust |
|---|---|
| RAII, destructors | ownership + `Drop` (automatic, deterministic) |
| `std::unique_ptr<T>` | `Box<T>` |
| `std::shared_ptr<T>` / `weak_ptr` | `Rc<T>`/`Arc<T>` + `Weak<T>` (often a sign to restructure ownership) |
| raw `T*` observers | `&T` / `&mut T` with lifetimes, or indices |
| `std::optional<T>` | `Option<T>` |
| `std::variant<…>` + `std::visit` | `enum` + `match` |
| exceptions | `Result<T, E>` + `?`; `panic!` only for bugs |
| class hierarchy + `virtual` | trait + `dyn Trait` (open set) or `enum` (closed set) |
| templates | generics with trait bounds; `macro_rules!` for what generics can't express (no specialization/SFINAE) |
| `constexpr` | `const fn`, `const` generics |
| operator overloading | `std::ops::{Add, Index, …}` traits, `PartialEq`/`PartialOrd` |
| copy constructor | `#[derive(Clone)]` — explicit `.clone()`; `Copy` for plain data |
| move semantics | moves are destructive and the default; no "moved-from" state |
| `const` member functions / `mutable` | `&self` vs `&mut self`; interior mutability with `Cell`/`RefCell`/`Mutex` |
| `std::vector`, `std::deque` | `Vec`, `VecDeque` |
| `std::map` / `std::unordered_map` | `BTreeMap` / `HashMap` |
| `std::string` / `std::string_view` | `String` / `&str` (UTF-8 enforced; use `Vec<u8>` for arbitrary bytes) |
| `std::span<T>` | `&[T]` |
| `std::thread`, `std::mutex`, `std::atomic` | `std::thread`, `Mutex<T>` (guards the data), atomics |
| `std::function` | `Box<dyn Fn…>` or generic `F: Fn…` |
| iterators + `<algorithm>` | `Iterator` adapters (`map`, `filter`, `fold`, `sort_by`, …) |
| header/source split, ODR | modules and crates; no headers |
| Boost.Asio / Beast | `tokio` / `hyper`/`axum` |
| Boost.Program_options | `clap` |
| Qt widgets | keep Qt via cxx-qt, or `slint`/`egui`/`iced` for new UIs |

Run `cargo riir crates boost qt eigen protobuf` for library equivalents.

## Behaviour traps

- **Integer overflow:** unsigned wraps in C++, signed is UB; Rust panics in debug. Use `wrapping_*`
  where the original relied on wrap-around.
- **Iteration order:** `std::map` is sorted (use `BTreeMap`), `unordered_map` order is arbitrary
  but tests may depend on it by accident.
- **Iterator invalidation bugs** in the original (mutating a container while iterating) won't compile
  in Rust — the fix changes behaviour; find out what the original actually did.
- **Exceptions across the boundary:** never let a C++ exception unwind through Rust frames or a Rust
  panic through C++. cxx converts declared `Result`s; for C ABI shims, `try/catch` in the shim.
- **Object identity:** C++ code that compares pointers or stores `this` in registries needs an
  explicit ID/handle design in Rust.
- **Debug runtime on Windows (MSVC):** Rust and the C++ that `cc` or `cxx-build` compile always use the release runtime
  (`/MD`), also in a debug build, so linking with C++ built with `/MDd` fails. Build that C++ with `/MD` (CMake:
  `CMAKE_MSVC_RUNTIME_LIBRARY=MultiThreadedDLL`), or set `CFLAGS=-MDd` and `CXXFLAGS=-MDd` for cargo.
- **Static initialisation order** and global constructors: make initialisation explicit (`OnceLock`).
- **Floating point:** `-ffast-math`, x87 extended precision or FMA contraction in the original can
  change low bits; compare with documented tolerances only when proven necessary.
- **`std::sort` isn't stable**; `std::stable_sort` is. Pick `sort_unstable`/`sort` accordingly.

## Strategy tips

- Start with self-contained algorithms and parsers that take/return plain data; leave object graphs
  with heavy inheritance for later (or forever).
- Don't mirror class hierarchies: design Rust types around data and ownership, keep the bridge
  as a thin translation layer.
- Keep one Rust static library per final binary; group bridges into one crate.
- Run C++ tests with ASan/UBSan while both sides coexist; fuzz every new Rust entry point.
