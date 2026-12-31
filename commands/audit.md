---
description: Audit Rust code for unsafe, raw pointers, static mut, unwraps and C-isms; get a crab score and a burn-down list
argument-hint: "[path]"
allowed-tools: Bash(cargo riir:*), Bash(cargo-riir:*), Read, Grep, Glob
---

Audit the Rust code at `$ARGUMENTS` (default: the current directory).

1. Run `cargo riir audit $ARGUMENTS` (`cargo-riir audit` where there is no `cargo`; install
   hint if missing: `npm install -g cargo-riir`, which needs no Rust, or
   `cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir`).
2. Delegate a review of the top hotspot files and every FFI boundary to the **unsafe-auditor** agent.
3. Give the user the crab score, the main hotspots and a prioritised burn-down list using the
   `idiomatic-rust-cleanup` skill (safety first, then idioms). Offer to fix the top item.
