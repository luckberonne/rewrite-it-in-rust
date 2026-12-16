---
description: Write a sober, evidence-based business case for migrating (part of) this project to Rust
argument-hint: "[audience, e.g. CTO, security team] [scope]"
allowed-tools: Bash(cargo riir:*), Bash(cargo-riir:*), Read, Grep, Glob, Write
---

Write a one-page business case for `$ARGUMENTS`. Use the "Convince my boss" section of the
`should-i-rewrite-it-in-rust` skill and facts from this codebase (`cargo riir scan` if available):
problem in their terms (incidents, CVE classes, costs, latency), proposed scope (incremental,
smallest valuable first wave), evidence with sources, costs and risks, success metrics and an exit
plan. No memes in this one — save the crabs for the README. If the honest answer is "don't", write
that case instead.
