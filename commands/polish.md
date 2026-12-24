---
description: Clean up a unit that already passed - small steps, the gate before each commit, numbers before and after
argument-hint: "[unit | path | N]"
---

Polish with `$ARGUMENTS`: nothing means the passed unit with the worst audit numbers, a unit id or a path means
that unit or the Rust under that path, a number `N` means `N` units in a row, worst first. Anything else: ask what
was meant.

Read and follow the "Polish" section of the **semi-automatic-migration** skill, with the **idiomatic-rust-cleanup**
skill for how to write the Rust. Claude Code specifics:

- If `cargo riir` is missing, say how to install it (docs/install.md) and stop.
- Do the steps in this context: the gate is the judge, not another agent. A gate can take minutes: run it in the
  background and edit nothing until it has answered.
- The plugin's hooks freeze no rule or case here, because no unit is pinned or being ported: the gate alone holds them. They still refuse you `unit reopen`, `unit answer`, `unit forget --restart` and accepting a difference, which are the person's, and writing `riir.migrate.toml` or `riir.ported.toml` by hand.
- Ask nothing in the middle. Pause with the summary after each unit, unless `N` was given.
- Only you commit, and only locally. Never push, never open a PR, never delete the original.
