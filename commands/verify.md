---
description: Prove a Rust port behaves exactly like the original (differential tests, corpus, fuzzing, performance)
argument-hint: "<old command or module> <new command or module>"
allowed-tools: Bash(cargo riir:*), Bash(cargo-riir:*), Bash(cargo test:*), Bash(cargo mutants:*), Read, Grep, Glob, Write, Edit
---

Verify parity between the original and the Rust port: `$ARGUMENTS`.

Delegate to the **parity-checker** agent (it follows the `rust-parity-testing` skill). For programs it
should use `cargo riir diff` (with the project's `riir.toml`, or `--old '<old> {}' --new '<new> {}' --inputs tests/parity/`)
and `cargo mutants` to check that the tests catch bugs; for libraries,
differential property tests; for parsers, a differential fuzz target.

Report the agent's verdict, every divergence with its minimal input, missed mutants, and the performance numbers.
