---
description: Scan a codebase and tell you how rewritable-in-Rust it is (languages, dependencies with Rust equivalents, migration waves, verdict)
argument-hint: "[path]"
allowed-tools: Bash(cargo riir:*), Bash(cargo-riir:*), Read, Grep, Glob
---

Scan the codebase at `$ARGUMENTS` (default: the current directory) for a migration to Rust.

1. If `cargo riir` is available, run `cargo riir scan $ARGUMENTS` and, for details,
   `cargo riir scan $ARGUMENTS --json`. Without Rust on the machine there is no `cargo`: the same program
   is `cargo-riir scan $ARGUMENTS`. If neither is there, tell the user it can be installed with
   `npm install -g cargo-riir` (no Rust needed) or
   `cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir`, and do a manual
   scan instead: count code per language, read the dependency manifests, find the most depended-upon
   leaf modules, and look for tests.
2. Summarise for the user in a few lines: dominant languages, verdict tier and score, what drives the
   score up or down, dependencies without a known Rust equivalent, import cycles, and the first 3–5
   candidate units with one-line reasons (use your knowledge of the code, not only the numbers).
3. Point to the language skill to use next and suggest `/riir:plan` to write the full plan.

Stay honest: if the verdict is "PLEASE DON'T", say so and explain what would change it.
