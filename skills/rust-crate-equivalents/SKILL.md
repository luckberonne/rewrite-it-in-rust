---
name: rust-crate-equivalents
description: Find the Rust crate that replaces a library from another ecosystem when porting - pip/PyPI, npm, Go modules, Maven/Gradle, NuGet, RubyGems, Composer, C/C++ libraries and common concepts (HTTP server, ORM, CLI parsing, logging, JSON, regex, dates, async, testing). Includes a curated table covering 1,200+ library names and how to evaluate crates that are not in it. Use when a migration plan lists dependencies, when asked "what is the Rust equivalent of X", or when choosing crates for a port.
license: MIT
metadata:
  version: "0.11.0"
  repository: "https://github.com/luckberonne/rewrite-it-in-rust"
---

# Rust crate equivalents

## How to look things up

1. If the `cargo riir` CLI is installed: `cargo riir crates requests flask lodash` (or
   `--from python|npm|go|maven|nuget|ruby|php|c|concept`, `--format json`).
   `cargo riir scan` already maps every dependency it finds in manifests and imports.
2. Otherwise read [references/crate-map.md](references/crate-map.md) — the same table, generated
   from `data/crate-map.toml` in this repository.
3. Not listed? Search lib.rs (`https://lib.rs/search?q=…`) and crates.io, then evaluate (below).

An empty mapping means "you don't need a crate": the standard library covers it, it's a
type-checking/dev-only tool, or the concept disappears in Rust (e.g. `@types/*`, `typing_extensions`).

## The short list (most ports need only these)

| Need | Crate(s) |
|---|---|
| Errors | `thiserror` (libraries), `anyhow` (applications) |
| Serialization | `serde` + `serde_json` / `toml` / `serde_yaml_ng` / `csv` / `quick-xml` |
| CLI | `clap` (derive) |
| Logging / tracing | `tracing` + `tracing-subscriber` (or `log` + `env_logger`) |
| HTTP client | `reqwest` (async; `blocking` feature), `ureq` (small, sync) |
| HTTP server | `axum` (on `tokio` + `tower`); `actix-web` |
| gRPC | `tonic` + `prost` |
| Async runtime | `tokio` |
| Database | `sqlx` (async, compile-time-checked SQL), `diesel` (ORM), `rusqlite`, `sea-orm` |
| Dates & time | `jiff` (time zones done right); `time` where a library asks for it |
| Regex | `regex` (no backreferences/lookaround — `fancy-regex` if you need them) |
| Data parallelism | `rayon` |
| Random | `rand` |
| Hashing / crypto | `sha2`, `blake3`, `rustls`, `ring`/`aws-lc-rs`, `argon2` |
| UUID | `uuid` |
| Testing | built-in `#[test]`, `proptest`, `insta`, `rstest`, `criterion`/`divan`, `cargo-fuzz` |
| Templates | `askama` (compile-time), `minijinja` (Jinja-compatible), `tera` |
| Python/JS/etc. bindings | `pyo3`+`maturin`, `napi-rs`, `uniffi`, `cxx`, `jni`, `magnus`, `rustler` |

## Evaluating an unlisted crate (5-minute check)

- **Maintenance:** last release and commit, open issue triage, number of maintainers.
- **Adoption:** downloads, reverse dependencies (lib.rs shows both), used by known projects.
- **Safety:** `unsafe` usage (`cargo geiger`), RustSec advisories (`cargo audit`), fuzzing.
- **Fit:** sync vs async (don't drag `tokio` into a CLI that doesn't need it), MSRV, feature flags,
  licence compatibility (`cargo deny check licenses`).
- **Behaviour:** does it match the *old* library's semantics (defaults, edge cases, formatting)?
  Write a parity test around the dependency before trusting it.

## Semantics that differ from the library you're replacing

- `regex`: linear-time, no backreferences or lookaround; Unicode-aware `\w`, `\d` by default (Python's
  `re` is also Unicode for `str`; JS `\d`/`\w` are ASCII, even with `u`).
- `serde_json`: rejects trailing commas/comments (use `json5` or `jsonc-parser` if inputs have them);
  map ordering follows the target type (`BTreeMap` sorted, `IndexMap` insertion, `HashMap` random).
  Go's `encoding/json` escapes `<`, `>`, `&` as `\u003c` etc.; serde_json doesn't.
- `jiff` vs Python `datetime`/JS `Date`: naive vs aware times, month indexing, parsing leniency.
- `chrono` and `chrono-tz` are unmaintained since 2026 (RUSTSEC-2026-0543): keep them in code that already
  uses them, don't add them to a new port.
- `reqwest`: doesn't follow `requests`' environment/proxy/retry defaults exactly; set timeouts explicitly.
- Floats: `format!("{}", 0.1 + 0.2)` prints `0.30000000000000004` like Python's `repr`, but `%g`/
  `toFixed`/`String.format` styles must be reproduced explicitly.
- Rounding: Rust `f64::round` rounds half away from zero; Python's `round` is half-to-even
  (use `round_ties_even`), Java's `Math.round` is half-up (`Math.round(-2.5) == -2`).

## Contributing a mapping

Edit `data/crate-map.toml` (one `[[entry]]` per library: `from`, `names`, `crates`, `note`), run
`cargo test`, then regenerate this skill's table with
`cargo run -- crates --all --format markdown > skills/rust-crate-equivalents/references/crate-map.md`.
