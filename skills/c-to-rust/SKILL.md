---
name: c-to-rust
description: Migrate C code to Rust incrementally - leaf-first module replacement behind the existing C ABI, c2rust transpilation and cleanup, bindgen/cbindgen, linking Rust static libraries into Make/CMake/Meson/Autotools builds, mapping C idioms (pointers, malloc/free, unions, macros, errno, varargs, goto cleanup, setjmp) to Rust, and the C behaviours that silently change in a port (integer promotion, overflow, char signedness, atoi/strtol leniency, locale, struct layout). Use when rewriting a C library, CLI, daemon or embedded code in Rust, or when cargo riir recommends the c-to-rust skill.
license: MIT
metadata:
  version: "0.10.0"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# C → Rust

C is the strongest case for a rewrite (memory safety) and the easiest to do incrementally (Rust speaks
the C ABI natively). Read `rewrite-it-in-rust` for the overall process; this skill is the C specifics.

## Pick an approach per module

| Approach | When | Result |
|---|---|---|
| **Manual port, leaf-first** (default) | Most code; you want idiomatic Rust | Safe Rust behind the same C header |
| **c2rust transpile, then clean up** | Large, well-tested codebase; need a fast, behaviour-identical start | Compiles quickly, but mostly `unsafe` C-in-Rust; needs `idiomatic-rust-cleanup` |
| **Wrap, don't port** | Stable, rarely changing, well-fuzzed code | Safe Rust wrapper over the C library (`*-sys` crate + safe API) |
| **New code in Rust only** | Old code is fine; new features are risky (parsers, network input) | Mixed codebase, risk front shrinks over time |

## Manual leaf-first loop

1. `cargo riir scan` / `cargo riir plan` → pick a wave-0 unit (a leaf; parsing and untrusted input first).
2. Create a Rust crate with `crate-type = ["staticlib"]` (or `cdylib`) next to the C code.
3. Implement the **same functions with the same signatures** as the C header, safe core inside
   (see `rust-ffi-boundary` for the template).
4. Generate the header with `cbindgen` and include it and the original header in one `.c` file: the compiler
   rejects any function whose two declarations differ. With a header you did not write, the defaults fail on
   every line (`conflicting types`): the original has `typedef struct {…} name;` and enum return types, cbindgen
   writes `struct Name` and `int32_t`. A `cbindgen.toml` that makes the check usable:

   ```toml
   language = "C"
   style = "type"                # `name *`, not `struct Name *`
   no_includes = true
   sys_includes = ["stdint.h", "stddef.h"]
   usize_is_size_t = true
   [export]
   exclude = ["Name"]            # the original header defines the struct
   [export.rename]
   "Name" = "name"
   ```

   Then `printf '#include "orig.h"\n#include "rust/check.h"\n' > check.c; cc -std=c99 -c check.c`. What is left
   is real: `const` that differs, an argument width. An enum return is not always a warning: gcc gives an enum
   without negative values the type `unsigned int`, so `int32_t` is `conflicting types` and `u32` only warns
   (`-Wenum-int-mismatch`); with a negative value the enum is `int`, so return `i32`. Keep the numbers. cbindgen
   prints `WARN: Can't find Name` for the type it was told to exclude: ignore it.
5. Remove the `.c` file from the build, link the Rust library instead, run the existing test suite. The program
   is then one binary made of the other `.c` files plus the library:
   `cc -o prog main.c other.c rust/target/release/libx.a <native-static-libs>`. Build the original's own unit
   tests the same way (their objects plus the library) and run them: they reach what the command line never does.
6. Differential-test old vs new (keep the old `.c` compiled into a test binary under another symbol
   prefix, or run `cargo riir diff` on the program: `old` is the all-C binary, `new` the mixed one).
   `cargo riir diff` only sees what the program's command line reaches: a NULL argument, a tiny output buffer, a
   `free(NULL)` or a reset in the middle is invisible to it, so the module's unit tests are the second half of the
   proof. Where there are none, write a small C driver that calls the module in those ways, as
   [`examples/c-to-rust-jsmn`](https://github.com/luckberonne/rewrite-it-in-rust/tree/main/examples/c-to-rust-jsmn) does with `parity/dump.c`.
7. Repeat; when callers of a module are all Rust, drop its C ABI and make it a normal Rust module.

### Linking the Rust library into the C build

```bash
cargo build --release -p mylib-ffi
cargo rustc --release -p mylib-ffi -- --print native-static-libs   # extra libs to link, e.g. -lpthread -ldl -lm
```

- **Make/Autotools:** add a rule that runs `cargo build --release`, link `target/release/libmylib_ffi.a`
  plus the native libs. Make the C objects depend on the generated header.
- **CMake:** `corrosion` — `FetchContent_Declare(Corrosion GIT_REPOSITORY https://github.com/corrosion-rs/corrosion.git GIT_TAG v0.6)`,
  `FetchContent_MakeAvailable(Corrosion)`, `corrosion_import_crate(MANIFEST_PATH rust/Cargo.toml)`,
  `target_link_libraries(app PRIVATE mylib_ffi)`.
- **Meson:** Rust is a first-class language (`project('x', 'c', 'rust')`), or call cargo via `custom_target`.
- **Cargo drives instead:** compile the remaining C from `build.rs` with the `cc` crate; Rust owns `main`.
- Only one Rust `staticlib` per final binary: each carries the Rust std, and with LTO or two different
  toolchains the link fails with `multiple definition of rust_eh_personality`. Group Rust code into one
  "umbrella" FFI crate.

## c2rust route

```bash
cargo install --locked c2rust   # needs CMake and the LLVM/clang dev packages: 15 or later; c2rust 0.22.1 does not build with 23
bear -- make            # or: cmake -DCMAKE_EXPORT_COMPILE_COMMANDS=1 .. ; or: compiledb make
c2rust transpile --emit-build-files compile_commands.json   # writes .rs files + a Cargo library project
c2rust transpile --emit-build-files --binary main compile_commands.json   # a program: name the file that has main()
```

- Expect `unsafe extern "C"` functions, raw pointers, `libc` types and a wall of `#![allow(...)]`.
  DARPA's TRACTOR program exists because this output is mostly unsafe — treat it as step 1 of 3.
- The project pins an old nightly in `rust-toolchain.toml`. Delete that file and build with stable first; keep
  the pin only if the code uses nightly features (C variadics, SIMD).
- Get the transpiled crate passing the **original** test suite before touching anything.
- Then refactor with `idiomatic-rust-cleanup`, one function at a time, tests green after each step.
- c2rust needs code that compiles with clang on the target; platform-specific `#ifdef` branches only
  get the branch active in that build.

## Idiom map

| C | Rust |
|---|---|
| `char *` text | `&str` / `String` (UTF-8) or `&[u8]` / `Vec<u8>` (bytes); `CStr`/`CString` only at the boundary |
| `T *buf, size_t len` | `&[T]` / `&mut [T]` |
| `malloc`/`calloc`/`free` | `Box<T>`, `Vec<T>`, `String`; drop frees |
| out-parameter + status code | return `Result<T, E>` |
| `errno` | `std::io::Error` (`last_os_error()` at the boundary) |
| `struct` + function pointer table | trait + impls, or `enum` + `match` |
| tagged `union` | `enum` with data |
| `#define` constants | `const`; flag sets → `bitflags` |
| function-like macros | `const fn` / `#[inline] fn` / `macro_rules!` |
| `#ifdef FEATURE` | `#[cfg(feature = "…")]` / `cfg(target_os = …)` |
| `goto cleanup` | RAII (`Drop`), `?` |
| `setjmp`/`longjmp` | `Result` propagation (never longjmp across Rust frames) |
| varargs (`printf`-style) | `format!`-style macros, slices, builders |
| `qsort`/`bsearch` | `sort_by`, `binary_search_by` |
| linked lists / intrusive lists | `Vec`, `VecDeque`, arenas with indices |
| global state | context struct passed explicitly; `OnceLock`/`Mutex` if unavoidable |
| `pthread_*` | `std::thread`, `Mutex<T>` (owns its data), `Condvar`, channels, `rayon` |
| `select`/`poll`/`epoll` loop | `mio` or `tokio` |
| `getopt` | `clap` |
| `signal()` handlers | `signal-hook`, `ctrlc` |
| reading binary structs with `fread(&s, sizeof s, …)` | explicit parsing (`from_le_bytes`, `zerocopy`, `nom`) |

## Behaviour traps (keep the old behaviour, mark with `// PARITY:`)

- **Integer promotion:** in C `uint8_t a + b` is computed as `int`; in Rust `u8 + u8` overflows (panics
  in debug). Widen explicitly or use `wrapping_add`.
- **Signed overflow** is UB in C; the binary does whatever the compiler did (usually wrap). Decide and
  test; use `wrapping_*`/`checked_*` deliberately.
- **`free(NULL)` and other lenient C:** `free(p)` ignores `p`, so the C `thing_free(NULL)` may never read the
  struct (the size passed to a custom `FREE(p, size)` macro is often unused, and the compiler drops the read).
  Callers and tests rely on it. Make every exported function accept NULL the way the C one did, and let the
  original's tests find the rest (the heatshrink decoder segfaulted in its own suite and in no `diff` run).
- **`char` signedness** is platform-defined (signed on x86 and on Apple/Windows ARM, unsigned on ARM Linux). Check comparisons like `c < 0`.
- **Shifts** by ≥ the bit width are UB in C; Rust panics in debug. `wrapping_shl` masks the amount.
- **`atoi`/`strtol`/`sscanf` leniency:** `atoi("12abc") == 12`, `atoi("x") == 0`; Rust `parse` errors.
  Port the leniency if callers rely on it.
- **Locale:** `isalpha`, `toupper`, `strtod` and `printf("%f")` depend on `setlocale`; Rust doesn't.
- **`printf` formatting:** `%g`, `%e`, padding and `%.*s` need explicit reproduction; compare outputs.
- **NUL-terminated strings** stop at the first `\0`; Rust strings may contain it.
- **Struct layout and endianness** in files/network formats: parse explicitly, don't `transmute`.
- **Uninitialised reads** or out-of-bounds bugs may have "worked"; the Rust port will panic or
  differ. Reproduce under ASan/Valgrind first, then decide what the correct behaviour is.
- **`sizeof(long)`/`int` widths** vary (LP64 vs LLP64 on Windows): use `c_long` at the boundary, fixed
  widths inside.

## Verification

- Run the original C test suite against the Rust implementation at every step.
- Build the C harness with `-fsanitize=address,undefined` and keep it in CI while both languages coexist.
- `cargo +nightly miri test` on the Rust side, `cargo fuzz` on every parser, `cargo riir audit`
  to track remaining `unsafe`.
