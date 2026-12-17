# Changelog

## 0.3.2 — 2026-12-17

- Release workflow: pass the repository explicitly when uploading `SHA256SUMS`, since the checksums
  job does not check out the repository.

## 0.3.1 — 2026-12-16

- Release workflow: refuse tags that do not match `Cargo.toml`, and publish `SHA256SUMS` with the
  binaries.
- READMEs: document the glibc 2.34 requirement for Linux binaries and refresh the tribunal commits.

## 0.3.0 — 2026-12-16

- `diff`: speed is measured over several runs (`--runs`, default 3; median, alternating order) and
  only claimed beyond the noise; otherwise it says "inconclusive". `--runs 1` runs each side once and
  claims nothing.
- `scan` and `audit`: `--card FILE.svg` and `--badge FILE.svg` draw a shareable card or badge locally.
- `crates`: npm micro-libraries (`left-pad`, `is-odd`…) answer "std: no crate needed".

## 0.2.5 — 2026-12-16

- `scan`: Perl `t/*.t` tests are counted.
- `scan`: from 80% Rust the verdict is "ALREADY RUST", with the rest listed as what is left.
- `scan`: CMake build tools (PkgConfig, Threads, Java, Doxygen…) are not dependencies.
- `scan`: a `Gemfile` in a non-Ruby project counts as development only.
- `scan`: `Example/` and other auxiliary folders are matched regardless of case.

## 0.2.4 — 2026-12-16

- `scan`: counts Haskell, Zig, OCaml, Clojure, F#, Visual Basic, Pascal, Crystal, Nim, Julia and
  Groovy. Before, a verdict could ignore most of a project.
- `scan`: C++ headers named `.h` are C++ even when the repository also has C files.
- `scan`: compiled `requirements.txt` files (pip-compile, uv) count direct dependencies only.
- `scan`: `dist/` and tool configs next to a `package.json` are not port targets.

## 0.2.3 — 2026-12-16

- `scan`: reads Android version catalogs written with `group` and `name`.
- `scan`: generated files (EF designers, protobuf, `@generated`, "DO NOT EDIT") are left out and counted.
- `scan`: build scripts and tool configs are no longer port targets.
- `scan`: a repository's own npm and Python packages are not counted as dependencies.
- `scan`: `dev` and `test` extras in `pyproject.toml` count as development only.
- `scan`: warns when the main code has no import graph (C#, for instance); `test-*` files are tests.

## 0.2.2 — 2026-12-16

- `scan`: Java and Kotlin packages named `example`, `samples`, `demo`, `testing`, `spec`… are no
  longer mistaken for example or test folders (`com.example` projects showed zero modules).
- `scan`: quoted `a:b` strings in Gradle files (compiler flags, task paths) are not dependencies.
- `scan`: a `requirements.txt` under `utils/` counts as development only.

## 0.2.1 — 2026-12-16

- `scan`: Java, Kotlin and Scala now link same-package references and wildcard imports.
- `scan`: reads dependencies from `setup.py` and `*.gemspec`; a repository's own gems are not counted.
- Skills: 14 factual fixes (JS regex, Go JSON, Java `Math.round`, c_char, PyO3 free-threading, cxx
  `build.rs`, jni and UniFFI commands, cargo-fuzz, C# / Rustler / `stdcall` notes).
- Crate map: `bincode` removed (RUSTSEC-2025-0141); `bcrypt` listed before `argon2`.

## 0.2.0 — 2026-12-16

Verdicts and dependency counts change in this release.

- `diff`: no more false "parity holds" (missing commands, crashes, non-UTF-8 output), file names are never
  run by the shell, `--timeout` kills the whole process tree, captured output is capped. A quoted `'{}'`
  is now rejected.
- `audit`: keeps auditing after a `#[cfg(test)]` item, discounts only `extern` items, and fails when there
  is no Rust to audit.
- `scan`: keeps source packages named `build`/`coverage`; ignores docs, tooling and indirect dependencies;
  resolves `<project/header.h>`, parenthesised Python imports and Ruby `require`; skips TypeScript type
  imports; ranks header-only units last.
- Fix the documented `cargo install` command. Linux binaries are built on an older glibc.

## 0.1.1 — 2026-12-16

- `scan`: top-level `t/` directories (Git, Perl) count as tests.
- `scan`: the language table header lines up when colours are on.
- `scan`: friendlier verdict for repositories with no source code.
- README: demo GIF, the RIIR Tribunal (verdicts for projects reported in ansuz/RIIR), 简体中文 translation.
- CI: optional crates.io publishing with Trusted Publishing.

## 0.1.0 — 2026-12-16

First release. 🦀

- 13 Agent Skills: `rewrite-it-in-rust`, `should-i-rewrite-it-in-rust`, `rust-ffi-boundary`,
  `rust-parity-testing`, `idiomatic-rust-cleanup`, `rust-crate-equivalents`, `c-to-rust`, `cpp-to-rust`,
  `python-to-rust`, `js-ts-to-rust`, `go-to-rust`, `java-kotlin-to-rust`, `other-languages-to-rust`.
- Claude Code plugin `riir` with 9 slash commands and 3 subagents (`rust-porter`, `parity-checker`,
  `unsafe-auditor`).
- `cargo riir` CLI: `scan`, `plan`, `crates` (1,200+ library names), `diff`, `audit`, `ferris`.
- `examples/wordfreq`: Python → Rust port with a 42-file parity corpus and a deliberately naive port.
