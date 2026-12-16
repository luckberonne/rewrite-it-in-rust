---
description: Port one unit (module, file group, package or function) to Rust behind its existing interface, with parity evidence
argument-hint: "<unit or path> [notes]"
---

Port `$ARGUMENTS` to Rust.

- If `RIIR_PLAN.md` exists, use it for context (wave, boundary, crates) and tick the unit when done.
- Delegate the work to the **rust-porter** agent with the unit name, the relevant plan section and the
  source language skill to follow. One unit only.
- When it reports back, delegate verification to the **parity-checker** agent with the old and new
  entry points.
- Summarise for the user: what changed, parity evidence, `// PARITY:` quirks kept, unsafe added, and
  what needs their decision. Don't remove the original implementation unless the user asks.
