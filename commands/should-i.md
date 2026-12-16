---
description: Honest go/no-go - should this project (or a part of it) be rewritten in Rust?
argument-hint: "[path or component]"
allowed-tools: Bash(cargo riir:*), Bash(cargo-riir:*), Read, Grep, Glob
---

Decide whether `$ARGUMENTS` (default: this repository) should be rewritten in Rust. Follow the
`should-i-rewrite-it-in-rust` skill: gather facts (run `cargo riir scan` if available), ask the user
only for what the code can't tell you (goals, team, deadlines), score it, and answer with the skill's
output format. "No" and "only this part" are valid, often correct, answers.
