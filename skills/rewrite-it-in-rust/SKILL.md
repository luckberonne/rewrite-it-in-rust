---
name: rewrite-it-in-rust
description: Migrate any codebase to Rust incrementally and safely ("RIIR"). Use when the user wants to rewrite, port, migrate, convert, transpile or oxidize a program, library, service or module from C, C++, Python, JavaScript, TypeScript, Go, Java, Kotlin, C#, Ruby, PHP, Swift, shell or any other language into Rust, or asks how to plan, sequence or de-risk such a migration. Drives the whole workflow - assess, pick a boundary, port leaf modules first, prove behavioural parity with differential tests, remove unsafe, cut over and delete the old code.
license: MIT
metadata:
  version: "0.13.0"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# Rewrite It In Rust (properly)

The meme says "rewrite it in Rust". The teams that shipped it say: **incrementally, behind a
boundary, with tests proving nothing changed**. This skill is the second version.

## Non-negotiables

1. **No big-bang rewrite.** Port one unit at a time. `main` builds, passes tests and can ship after every step.
2. **A port changes the language, not the behaviour.** Bug-for-bug. Fixes and refactors go in separate PRs, after parity is proven.
3. **No parity evidence, not done.** "It compiles" is not evidence. Report how many inputs were compared and how many differed.
4. **`unsafe` lives at the boundary only**, every block with a `// SAFETY:` comment explaining why it holds.
5. **Don't transliterate.** c2rust/LLM output that mirrors C or Python line by line is a draft. The finished port uses ownership, `Result`, `Option`, iterators and enums.
6. **Respect a "no".** If the assessment says "hot paths only" or "don't", do that, and say so plainly.

## Tooling (optional but faster)

The `cargo riir` CLI automates the mechanical parts. Check with `cargo riir --version`. If missing,
offer to install it (`cargo install --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir`);
if the user declines, do the same steps by hand as described below.

| Command | Does |
|---|---|
| `cargo riir scan [path]` | Languages, deps → crates, leaf-first targets, crab score (`--json` for you) |
| `cargo riir plan [path] -o RIIR_PLAN.md` | Leaf-first migration plan with waves and a checklist; run it again to update it, ticks and notes are kept (`--force` starts over) |
| `cargo riir crates <names…>` | Rust equivalents of libraries/concepts |
| `cargo riir diff --old '<cmd> {}' --new '<cmd> {}' --inputs <dir>` | Differential test old vs new: exit code and stdout; stderr too with `--compare-stderr`, and the files written to `{out}` |
| `cargo riir diff` (with a `riir.toml`) · `--record`, then `cargo riir status` | The same check from the project's parity contract; parity over time, per commit. A program that keeps state in files: `cwd = "fresh"` and `steps` |
| `cargo riir audit [path] --fail-under 75` | `unsafe`/`unwrap`/transliterated-C smells, CI gate |

If the `riir` MCP server is connected (`cargo riir mcp`), its `scan`, `plan`, `crates`, `status` and
`audit` tools return the same data: JSON for `scan`, `crates`, `status` and `audit`, Markdown for
`plan`; prefer them to the shell. Long results come in pages; call again with the `offset` the note
gives. `diff` is a tool only when the user started the server with `--allow-diff`; it runs
`./riir.toml` and takes no commands or inputs. Otherwise run `cargo riir diff` in the shell.

## Workflow

### Phase 0 — Assess (load `should-i-rewrite-it-in-rust`)

- Run `cargo riir scan <path> --json` or inventory by hand: languages and line counts, manifests,
  test suites, entry points, build system, platforms, who consumes the code (ABI? CLI? HTTP? Python import?).
  Vendored test frameworks (`greatest.h`, `munit.h`, `unity.h`, `catch.hpp`, `doctest.h`) that only tests include, and `stb_*.h` libraries, are listed in `left_out` with the reason, and are not first targets; headers without code come after the modules.
  Once a port has started, `rust_side` says which files were left out because they only serve the new crates.
- Ask only what you cannot discover: the **goal** (memory safety, speed, footprint, single binary,
  maintainability), **end state**, and hard constraints (platforms, deadlines, public API/ABI).
- If the verdict is "please don't" or "hot paths only", propose that scope instead of a full port.

### Phase 1 — Choose the end state and the boundary

End states (decide up front, write it in the plan):

| End state | Meaning | Typical for |
|---|---|---|
| **A. Replacement** | Rust binary/library replaces the original; bindings are temporary scaffolding | CLIs, services, C libraries |
| **B. Rust core + permanent bindings** | Callers stay in the old language and call Rust | Python/JS/Ruby packages, mobile apps |
| **C. Long-lived mix** | Old host keeps running, Rust grows inside it | Large C++ apps, firmware |

Boundaries ("seams"):

- **In-process FFI** — C ABI, `cxx`, PyO3, napi-rs, JNI, UniFFI. Fast, fine-grained, needs care → load `rust-ffi-boundary`.
- **Process boundary** — CLI with stdin/stdout, HTTP/gRPC behind a router (strangler fig). Simple, coarse, great for Go/Java/C# services and scripts.
- **Data boundary** — same files/DB/queue, new binary. Batch jobs, COBOL, ETL.

Load the language skill for the details:

| Source | Default boundary | Skill |
|---|---|---|
| C | Rust staticlib exporting the same C ABI | `c-to-rust` |
| C++ | `cxx` bridge or C ABI shim | `cpp-to-rust` |
| Python | PyO3 extension module via maturin | `python-to-rust` |
| JavaScript / TypeScript | napi-rs addon, or WASM via wasm-bindgen | `js-ts-to-rust` |
| Go | process/service boundary (gRPC/HTTP) | `go-to-rust` |
| Java / Kotlin / Scala | JNI, Java FFM, UniFFI (Android) or service boundary | `java-kotlin-to-rust` |
| C#, Ruby, PHP, Swift, Elixir, Lua, R, Dart, Fortran, Shell, Perl, COBOL | see skill | `other-languages-to-rust` |

### Phase 2 — Safety net before any Rust (load `rust-parity-testing`)

1. Existing build and tests green on every supported platform. Delete dead code (free to not port).
2. Characterization tests where coverage is thin: capture what the program **does**, not what it should do.
3. Build a parity corpus in `tests/parity/` (real inputs, edge cases, past bug reproducers).
4. `git tag last-before-rust` so later bugs can be checked against the original.

### Phase 3 — Rust in the build

Add a Cargo crate next to the existing code and make the existing build call it. Ship a trivial
Rust function through the real build and CI on every platform **before** porting real logic.
Typical layout:

```
repo/
├── legacy/ or src/        # original code, shrinking
├── rust/                  # Cargo workspace, growing
│   ├── Cargo.toml
│   └── crates/mylib-core/ # pure Rust logic (no FFI types here); not plain `core`, which shadows Rust's own
│       crates/mylib-ffi/  # thin boundary crate (C ABI / PyO3 / napi)
└── tests/parity/          # shared corpus
```

Keep FFI types out of the core crate: the core takes and returns plain Rust types; the boundary
crate converts.

### Phase 4 — Port leaf-first (the loop)

Repeat per unit, one unit per PR:

1. **Pick** the next unit: a leaf (depends on nothing internal not yet ported), small, used by others,
   ideally parsing/decoding (highest safety payoff). `cargo riir plan` lists them in waves. A unit
   marked "not certain to be a leaf" has imports the tool could not follow (computed at run time,
   generated files, an alias it does not know), and one that "loads alone" imports the rest inside
   its functions: read those imports before you choose it.
2. **Read** the original completely, plus its tests and every caller. Write down the observable
   behaviour: outputs, errors, exit codes, side effects, edge cases (empty, huge, unicode, negative,
   NaN, overflow, ordering, locale, time zone).
3. **Model data first**: Rust types (structs/enums) for what the unit manipulates, then functions.
4. **Port the tests first or alongside**, then the code. Bug-for-bug: if the original has a quirk,
   keep it and leave a `// PARITY:` comment; open an issue to fix it later. A translated test asserts
   what the original asserts: same values, same cases, no wider tolerance. If it fails, the port is wrong.
   Arguments, file names and input can be bytes that are not UTF-8: `args_os` and `&[u8]`, not `args` and
   `from_utf8_lossy`, unless the original fails or replaces them too.
5. **Prove parity**: ported tests + differential run on the corpus (`cargo riir diff` or an
   in-process proptest comparing old and new). Fuzz parsers (`cargo fuzz`).
6. **Switch callers** (behind a flag when possible), then **delete** the old implementation once
   nothing calls it.
7. Commit with the parity evidence in the PR description:
   `Parity: 1,240 inputs, 0 diffs (cargo riir diff). Fuzzed 10 min, 0 crashes. unsafe: 0.`

### Phase 5 — Make it Rust, not C-in-Rust (load `idiomatic-rust-cleanup`)

After parity holds: remove transliteration smells, shrink `unsafe`, run
`cargo clippy --all-targets -- -D warnings`, `cargo riir audit --fail-under 75`, Miri on boundary
code. Each cleanup PR keeps the parity suite green.

### Phase 6 — Cut over

Benchmark old vs new (`hyperfine`, `criterion`) and record numbers. Remove scaffolding bindings if
the end state is A. Delete the old toolchain from CI. Update docs. That last deletion is the most
satisfying commit of the project; let the user make it if they want.

## Behaviour traps (where ports silently diverge)

Check every one that applies to the unit you are porting:

- **Integer overflow**: C signed overflow is UB, unsigned wraps; Java/Go/C# wrap silently; Python ints
  never overflow; JS numbers are f64 (exact only to 2^53). Rust panics in debug and wraps in release
  → use `wrapping_*`, `checked_*`, `i128` or `num-bigint` explicitly.
- **Division and modulo of negatives**: Python `//` and `%` floor; C, Rust, Go, Java truncate.
  For positive divisors use `div_euclid`/`rem_euclid`; otherwise implement floor division explicitly.
- **Rounding**: Python `round()` is half-to-even (`f64::round_ties_even`); Rust `round()` is
  half-away-from-zero; Java `Math.round(-2.5)` is `-2`.
- **Strings**: Rust `String` must be UTF-8. Python indexes code points, JS/Java/C# UTF-16 units,
  C/Go bytes. `len()` differs; slicing a `str` at a non-char boundary panics. Non-UTF-8 data →
  `Vec<u8>`, `OsString`, or `bstr`.
- **Float formatting**: Python prints `1e16` as `1e+16`, Rust `{}` prints `10000000000000000`;
  C `%g`, JS `toString` and Go `%v` all differ. Match the original format explicitly.
- **Map iteration order**: Python dicts keep insertion order; Go's `encoding/json` sorts map keys;
  Rust `HashMap` is randomized → `IndexMap` or `BTreeMap` when order is observable.
- **Sorting**: `sort` is stable, `sort_unstable` is not; floats need `total_cmp`; JS default sort
  compares as strings.
- **Regex dialect**: the `regex` crate has no backreferences or lookaround (`fancy-regex` does).
  Python `\w` and `.lower()` are Unicode-aware; `is_ascii_*` helpers are not.
- **Side effects in assertions**: a release build does not evaluate the argument of `debug_assert!`, so
  `debug_assert!(stack.pop().is_some())` stops popping. Do the call first and assert on its result. C's `assert` runs
  unless `NDEBUG` is defined → `assert!`. `cargo clippy -- -W clippy::debug_assert_with_mut_call` finds the calls that
  take `&mut`.
- **I/O**: Rust's stdout is line-buffered even when piped → wrap it in `BufWriter` for bulk output.
  Exit codes and stderr messages are part of the interface; a Rust panic exits with 101.
- **Time**: local time zone, DST, `strftime` dialects, epoch units (ms in JS/Java, s in Python/C).
- **Recursion**: deep recursion that Python/Java tolerated may overflow Rust's stack (spawned threads
  default to 2 MiB) → make it iterative.
- **Concurrency assumptions**: code that was "thread-safe" thanks to the GIL or JS's single thread
  is not automatically so. Let the compiler tell you (`Send`/`Sync`), don't `unsafe impl` around it.

## Working with the user

- Show the plan (`RIIR_PLAN.md`) and agree on end state + first unit before porting.
- Keep the plan's checkboxes current; it is the migration's single source of truth.
- Prefer many small PRs over one heroic one. Ask before deleting old code.
- When a parity diff appears, show the input, both outputs, and whether the original or the port
  is "wrong" — but keep the original's behaviour unless the user decides otherwise.
- Never claim speedups you did not measure.
