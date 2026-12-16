---
description: Find Rust crate equivalents for libraries from pip, npm, Go, Maven, NuGet, gems, Composer or C/C++
argument-hint: "<library> [library...]"
allowed-tools: Bash(cargo riir:*), Bash(cargo-riir:*), Read
---

Find the Rust equivalents of: `$ARGUMENTS`.

Run `cargo riir crates $ARGUMENTS` if available; otherwise use the `rust-crate-equivalents` skill and
its `references/crate-map.md`. For anything unmapped, suggest candidates and how to evaluate them.
Mention semantic differences that could break parity (formatting, defaults, ordering, regex features).
