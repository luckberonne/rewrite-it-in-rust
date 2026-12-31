---
description: Write RIIR_PLAN.md - an incremental, wave-by-wave plan to migrate this codebase to Rust
argument-hint: "[path] [extra instructions]"
allowed-tools: Bash(cargo riir:*), Bash(cargo-riir:*), Read, Grep, Glob, Write, Edit
---

Create a migration plan for `$ARGUMENTS` (default: the current directory). Follow the
`rewrite-it-in-rust` skill.

1. Generate the skeleton: `cargo riir plan <path> -o RIIR_PLAN.md` (`cargo-riir plan` where
   there is no `cargo`; install hint if missing: `npm install -g cargo-riir`, which needs no Rust, or
   `cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir`; without the CLI,
   write the same sections by hand).
2. Read the generated plan and the code it points at, then refine `RIIR_PLAN.md` in place:
   - confirm or reorder wave 0 using what you learn from the code (I/O boundaries, global state,
     untrusted input, hot paths: if the user has a profile, run `cargo riir plan <path> --profile FILE -o RIIR_PLAN.md` and read
     "Where the time goes": a ceiling is the most a port could gain, not a forecast);
   - in a git checkout, `--history` adds "What changes (git history)": files that change often (a branch porting
     them goes stale) and pairs that change together with no import between them. Counts only: read both files
     before deciding what they have in common; a shallow clone or a missing `git` is said in the section;
   - follow by hand the imports listed under "Imports missing from the graph", and move the units
     that turn out not to be leaves;
   - choose the boundary per unit (FFI, native extension, process boundary) and name the tools;
   - mark dependencies that need a decision (no crate, partial equivalent, keep calling the old one);
   - list the behaviour traps that apply to this codebase (from the language skill);
   - for each cycle under "Dependency cycles to break first", read the edge the plan names (the one with fewest
     imports) and decide: cut it, or port the cycle whole; units marked "split first" (over 1,000 lines) get
     split before they are ported;
   - define parity evidence per wave and the rollback switch.
3. Keep the plan honest: if parts should stay in the original language, say so.
4. Finish with a short summary and the first unit to port (`/riir:port <unit>`).
