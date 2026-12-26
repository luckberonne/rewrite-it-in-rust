---
name: idiomatic-rust-cleanup
description: Turn a literal or machine-translated port (c2rust output, line-by-line translations from C, C++, Java, Go, Python or JS) into idiomatic, safe Rust without changing behaviour - remove unsafe, raw pointers and static mut, replace index loops and out-parameters, introduce ownership, Result-based errors, enums, slices, iterators and newtypes, and burn down clippy lints. Use after a first-pass port works, when cargo riir audit reports a low crab score, or when code "looks like C wearing a crab costume".
license: MIT
metadata:
  version: "0.10.0"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# From "compiles" to idiomatic

Order of operations: **make it work (parity) → make it safe → make it idiomatic → make it fast.**
Every step keeps the parity suite green (see `rust-parity-testing`). Commit after each small step.

## Measure first

```bash
cargo riir audit .                 # crab score + unsafe/raw pointer/unwrap/clone counts per file
cargo clippy --all-targets -- -W clippy::pedantic   # skim; fix the meaningful ones
cargo geiger                       # unsafe in your dependency tree (optional)
```

Work file by file, worst score first. Re-run the audit and put before/after numbers in the PR.

## Safety burn-down (c2rust / C-style code)

1. **Globals:** `static mut` → pass state explicitly (a context struct); if truly global, use
   `static X: Mutex<T>` / `OnceLock<T>` / `LazyLock<T>` / atomics.
2. **Pointer + length → slices:** `(*const T, usize)` → `&[T]`; `*mut T` out-params → return values
   or `&mut T`. Convert at the boundary once, then everything inside takes slices.
3. **`libc::malloc`/`free` → owned types:** `Box<T>`, `Vec<T>`, `String`. Arrays allocated with a
   count become `Vec<T>` / `Box<[T]>`.
4. **C strings → `&str`/`String`** (or `&[u8]`/`Vec<u8>` when the data isn't guaranteed UTF-8 —
   be honest about that; `bstr` helps).
5. **Linked structures:** owned trees → `Box`/`Vec<Node>`; graphs or parent pointers → indices into
   a `Vec` (arena, `slotmap`, `petgraph`). Avoid `Rc<RefCell<…>>` webs.
6. **Unions / tag + union → `enum`** with data.
7. **`goto cleanup` → RAII** (`Drop`), early returns and `?`.
8. **Integer flags / `#define` constants → `enum`** or `bitflags`.
9. Shrink every remaining `unsafe` block to the minimum and write a `// SAFETY:` comment proving it.

c2rust-specific: delete the `#![allow(...)]` wall at the top of each file and fix what appears;
replace `core::ffi::c_int` etc. with Rust integer types inside the core; remove
`#[no_mangle]`/`extern "C"` from functions that are no longer called from C.

## Smell → fix table

| Smell | Idiomatic Rust |
|---|---|
| `for i in 0..v.len() { v[i] … }` | `for x in &v` / `iter().enumerate()` / `zip` / `windows` / `chunks` |
| Return `-1`/`NULL`/sentinel on error | `Result<T, E>` (`thiserror` for libraries, `anyhow` for apps) |
| `bool` success + out-parameter | return `Option<T>` / `Result<T, E>` |
| Exceptions used for control flow (Java/Python) | `Result` + `?`; match on error enum |
| `null` / `None` checks everywhere | `Option<T>` once at the edge, plain `T` inside |
| Getter/setter class hierarchy | struct with pub fields or methods; traits only for real polymorphism |
| Abstract base class + 1 implementation | a struct; add a trait when a second impl exists |
| Visitor pattern over a closed set | `enum` + `match` |
| Inheritance for code reuse | composition + traits with default methods |
| `.clone()` to silence the borrow checker | borrow (`&T`), restructure, or `Rc`/`Arc` when sharing is real |
| `.unwrap()` in library code | propagate with `?`; keep `expect("why this cannot fail")` for invariants |
| `String` params | `&str` (or `impl AsRef<str>`); `&[T]` instead of `&Vec<T>` |
| Stringly typed IDs / units | newtypes: `struct UserId(u64)`, `struct Meters(f64)` |
| Many bool parameters | an options struct or enums |
| Manual `impl` of Debug/Clone/PartialEq | `#[derive(...)]` |
| Builders/factories mirrored from Java | `Default` + struct update syntax, or a small builder only if needed |
| Go `if err != nil { return err }` | `?` |
| Go goroutines + channels everywhere | plain functions first; `rayon` for data parallelism; `tokio` only for I/O concurrency |
| Python dicts as records | `struct` + `serde` |
| Mutable global config / singletons | pass a `&Config`; `OnceLock` if it must be global |
| `as` casts between integer sizes | `try_from` / `From`; keep `as` only when truncation is the intended (ported) behaviour, with a `// PARITY:` note |

## A port that mirrors the original's file

A literal port of a script is often one long file with one struct that holds everything.

- Split by responsibility, not by size. A child module of the struct's module (`app/dates.rs` next to `app.rs`)
  can hold another `impl` block and sees the private fields: moving a method there changes only `use` lines and
  `pub(super)`.
- Then give each group of fields its own type, and pass that instead of the whole struct.
- Remove what only pointed at the original: line numbers passed around and never used, names that mean nothing
  outside it. The messages a user sees and the `// PARITY:` comments stay.

## Keep behaviour while cleaning

Idiomatic rewrites are where silent behaviour changes sneak in:

- `wrapping_*` vs panicking arithmetic: C/Java/Go integer overflow wraps (or is UB in C); Rust debug
  builds panic. Use `wrapping_add` etc. where the original relied on wrap-around.
- Iteration order: replacing a list with `HashMap` changes output order; use `BTreeMap`/`IndexMap`
  if order is observable.
- Sorting: `sort` is stable, `sort_unstable` isn't; the original's sort may have been either.
- Float formatting differs between languages; compare outputs, don't assume.
- Error *messages* may be part of the contract.

## Lints worth enabling once clean

```toml
# Cargo.toml
[lints.rust]
unsafe_op_in_unsafe_fn = "deny"
[lints.clippy]
undocumented_unsafe_blocks = "warn"
unwrap_used = "warn"          # in library crates
cast_possible_truncation = "warn"
needless_pass_by_value = "warn"
redundant_clone = "warn"
```

Before the port starts, `examples/lints` of this repository has a set that looks for the mistakes of a port, ready to copy.

`#![forbid(unsafe_code)]` on the core crate once it's clean is the best badge there is.

## Performance (only after parity + safety)

Profile first (`cargo flamegraph`, `perf`, `samply`). Usual wins: avoid per-item allocation, reuse
buffers, `BufReader`/`BufWriter`, `&str` slicing instead of copying, `rayon` for embarrassingly
parallel loops, `memchr`, faster hashers (`foldhash`/`ahash`) where DoS resistance isn't needed,
release profile with `lto = true` and `codegen-units = 1`.
