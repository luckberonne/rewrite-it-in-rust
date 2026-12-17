# Changelog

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
