---
name: rust-ffi-boundary
description: Design and implement the boundary between Rust and existing code during a migration - C ABI exports with cbindgen, bindgen imports, opaque handles, ownership and freeing rules, strings and slices, error codes, panics across FFI, threads and callbacks, build integration (cc, corrosion, CMake, Make), and process boundaries (strangler fig over HTTP/gRPC/stdin). Use when exposing Rust to C/C++/Python/JS/Java/C#/Go callers, calling legacy code from Rust, writing extern "C" or #[unsafe(no_mangle)] functions, or debugging crashes at a language boundary.
license: MIT
metadata:
  version: "0.10.0"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# The Rust ↔ legacy boundary

Most migration bugs live here. Keep the boundary **narrow, coarse-grained, boring and tested**.

## Design rules

1. **Few crossings.** Pass a whole buffer, request or batch per call — not one element per call.
   Without cross-language LTO the calls are not inlined, and every crossing needs conversion.
2. **Two crates.** `mylib-core` (pure, safe Rust, no FFI types) and `mylib-ffi` (thin: convert, call the
   core, convert back). All `unsafe` lives in the second. Don't name a crate plain `core`: it shadows the
   standard library's, and derives such as `thiserror`'s stop compiling.
3. **One owner per allocation.** Whoever allocates frees. Rust memory is freed by a Rust
   `*_free` function; C memory by C's `free`. Mixing allocators is undefined behaviour.
4. **Opaque handles over shared structs.** Expose `*mut Thing` created by `thing_new` and destroyed
   by `thing_free`; add getters/setters. Only `#[repr(C)]` plain-data structs cross by value.
5. **Never let a panic escape.** Since Rust 1.81 a panic unwinding out of an `extern "C"` function
   aborts the process. Catch it at the boundary and turn it into an error code. This needs the default
   `panic = "unwind"`: with `panic = "abort"` in the profile, `catch_unwind` catches nothing.
6. **Prefix and document every symbol** (`mylib_…`) and keep the header generated, never hand-written.
7. **Threads stay on their side.** Avoid sharing mutable data across the boundary; if callbacks run
   on other threads, require `Send + Sync` and document which thread calls what.

## Edition 2024 syntax

```rust
// Exporting: the attribute is unsafe because symbol names are global.
#[unsafe(no_mangle)]
pub extern "C" fn mylib_version() -> u32 { 1 }

// Importing: extern blocks must be marked unsafe.
unsafe extern "C" {
    fn legacy_checksum(data: *const u8, len: usize) -> u32;
}
```

## Template: opaque handle + errors + panic safety

```rust
use std::ffi::{c_char, CStr};
use std::panic::{catch_unwind, AssertUnwindSafe};

pub struct Parser { inner: mylib_core::Parser }

#[repr(C)]
pub enum MylibStatus { Ok = 0, NullArg = 1, InvalidUtf8 = 2, ParseError = 3, Panic = 99 }

/// Run `f`, converting panics into `MylibStatus::Panic`.
fn guard(f: impl FnOnce() -> MylibStatus) -> MylibStatus {
    catch_unwind(AssertUnwindSafe(f)).unwrap_or(MylibStatus::Panic)
}

#[unsafe(no_mangle)]
pub extern "C" fn mylib_parser_new() -> *mut Parser {
    Box::into_raw(Box::new(Parser { inner: mylib_core::Parser::default() }))
}

/// # Safety
/// `p` must come from `mylib_parser_new` and not be used after this call. NULL is a no-op.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mylib_parser_free(p: *mut Parser) {
    if !p.is_null() {
        // SAFETY: p was created by Box::into_raw in mylib_parser_new and is freed exactly once.
        drop(unsafe { Box::from_raw(p) });
    }
}

/// # Safety
/// `p` must be a live parser; `input` a NUL-terminated string; `out_count` writable.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn mylib_parse(p: *mut Parser, input: *const c_char, out_count: *mut usize) -> MylibStatus {
    guard(|| {
        if p.is_null() || input.is_null() || out_count.is_null() {
            return MylibStatus::NullArg;
        }
        // SAFETY: checked non-null above; caller guarantees validity and NUL termination.
        let (parser, input) = unsafe { (&mut *p, CStr::from_ptr(input)) };
        let Ok(text) = input.to_str() else { return MylibStatus::InvalidUtf8 };
        match parser.inner.parse(text) {
            Ok(n) => {
                // SAFETY: checked non-null above.
                unsafe { *out_count = n };
                MylibStatus::Ok
            }
            Err(_) => MylibStatus::ParseError,
        }
    })
}
```

Add `mylib_last_error_message()` (thread-local `String` + a free function) if callers need details.

## Data across the boundary

| Data | Into Rust | Out of Rust |
|---|---|---|
| C string | `CStr::from_ptr(p)` then `to_str()` (UTF-8) or `to_bytes()` | `CString::new(s)?.into_raw()` + `mylib_string_free` that calls `CString::from_raw` |
| Bytes / arrays | `(ptr, len)`; if `len == 0` don't call `from_raw_parts` with a null ptr | caller-provided buffer `(buf, cap, *out_len)`, return "needed size" when too small |
| Structs | `#[repr(C)]` plain data only | same |
| Enums | receive `c_int`, convert with `TryFrom` (an invalid discriminant in a Rust enum is UB) | `#[repr(C)]`/`#[repr(u32)]` fieldless enums |
| Optional pointer | `Option<&T>`, `Option<NonNull<T>>` or `Option<extern "C" fn(..)>` (null-pointer optimisation is guaranteed) | same |
| bool | `bool` is 1 byte, matches C `_Bool`/`bool` | same |
| Callbacks | `extern "C" fn(*mut c_void, ...)` + a `*mut c_void` user-data pointer | — |

Use `std::ffi::{c_int, c_long, c_char, c_void}`; never assume `long` is 64-bit (it's 32-bit on Windows).

## Generating bindings

- **Rust → C header:** `cbindgen` (`cbindgen --config cbindgen.toml --crate mylib-ffi --output include/mylib.h`,
  or from `build.rs`). Commit the header or regenerate in CI and diff it. The file named by `--config` must
  exist; the defaults write a C++ header and unprefixed C enumerators (a global `Ok`), so start from:

  ```toml
  # cbindgen.toml
  language = "C"
  usize_is_size_t = true      # otherwise usize becomes uintptr_t
  [enum]
  prefix_with_name = true     # MylibStatus_Ok
  ```
- **C header → Rust:** `bindgen` (in `build.rs`, or pre-generated and committed for reproducible builds: one file per
  target). The type of a C enum changes with the platform: the same `enum { RED, GREEN }` is `c_uint` on Linux and
  Windows-GNU, `c_int` on Windows-MSVC. Name bindgen's alias in your code, never `u32`. To see another target:
  `bindgen x.h -- --target=x86_64-pc-windows-msvc`.
- **Compile C from Cargo:** `cc` crate in `build.rs` (`cc::Build::new().file("legacy/x.c").compile("legacy")`).
- **C++:** prefer `cxx` (safe, typed bridge); see `cpp-to-rust`.
- **Linking a Rust staticlib into C/C++:** `crate-type = ["staticlib"]`; get the extra system
  libraries with `cargo rustc --release -p mylib-ffi -- --print native-static-libs`.
- **CMake:** `corrosion` (`corrosion_import_crate(MANIFEST_PATH rust/Cargo.toml)` then
  `target_link_libraries(app PRIVATE mylib_ffi)`).
- **Cross-language LTO** (optional, for hot boundaries): build the Rust staticlib with
  `RUSTFLAGS="-Clinker-plugin-lto"` and compile and link the C with `clang -flto=thin -fuse-ld=lld -O2`. Use a
  clang and lld of the same LLVM major version as rustc (`rustc -vV`).

## Process boundary (strangler fig)

When in-process FFI is awkward (Go, JVM services, scripts, separate deploys):

- Put a router/proxy in front of the old service; move one route at a time to the Rust service
  (axum or tonic sharing the same `.proto`); keep a kill switch per route.
- For batch tools: same CLI contract (args, stdin, stdout, exit code), swap the binary, verify with
  `cargo riir diff`.
- Version the contract (OpenAPI/proto/JSON schema) and test both implementations against it.

## Testing the boundary

- Unit-test exported functions **from Rust** (call the `extern "C"` fns in `#[test]`s) and run them
  under Miri: `cargo +nightly miri test -p mylib-ffi`. Miri catches use-after-free, leaks,
  misalignment and invalid enum values on the Rust side (it cannot execute real C code).
- Test the C side with a small C/C++ harness under AddressSanitizer or Valgrind.
- Fuzz the boundary entry points (`cargo fuzz`) with arbitrary bytes and lengths, including 0 and
  NULL pointers.
- Check the generated header in CI so signature drift fails the build.

## Smells to fix immediately

- `Box::from_raw` on a pointer that came from `malloc` (or `free` on a Rust allocation).
- `CStr::from_ptr` on data that is not NUL-terminated; storing a borrowed C pointer past the call.
- `&mut` created from a pointer that is also reachable from another live `&`/`&mut`.
- Rust enums or `String`/`Vec` passed by value through `extern "C"`.
- `unwrap()` in an exported function without a `catch_unwind` guard.
- Hundreds of tiny exported functions called in tight loops — batch them.
