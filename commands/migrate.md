---
description: Migrate the next unit to Rust (or N units, or the whole wave) - pin the cases, port, gate, check, commit, pause
argument-hint: "[N | wave | whole]"
---

Migrate with `$ARGUMENTS`: nothing means one unit, a number `N` means that many in a row, `wave` means until
every unit of the plan's current wave has passed (or something below stops the run), `whole` means the whole
program as one unit (the skill's "The whole program at once"). Anything else: ask what was meant.

Read and follow the **semi-automatic-migration** skill, step by step. It is resumable: always start with
`cargo riir next --resume` and `git status --short`, and go to the step that says. Claude Code specifics:

- If `cargo riir` is missing, say how to install it (docs/install.md) and stop.
- Say once, before the first unit: each round runs at least three agent contexts (cases, port, check) and
  builds and fuzzes at every attempt, so it costs several times a single-shot port; one unit first is
  the way to see the cost. The person can stop at any pause.
- Hooks: if `riir.migrate.toml` exists and the project has no `cargo riir hooks` settings and the plugin's
  hooks are not on (`/hooks` lists them), say once that the rules are then held by the gate alone, and that
  `cargo riir hooks` prints the settings. Do not wait for an answer; print, never write, the settings.
- Step 2: delegate to the **case-pinner** agent (give it the unit, its brief, the original's path). Run
  `cargo riir diff --self-check` yourself before you pin: it has to exit 0. Do not wait for the person: the
  contract and the cases of the first unit go in the summary.
- Step 3 and 5: delegate to the **rust-porter** agent in a new context for each fresh start (give it the unit,
  `cargo riir next` brief, the failure and the three lines of what was tried). It runs the gate itself.
- Step 6: delegate to the **parity-checker** agent, not the one that ported.
- A unit the gate calls `NOT IN USE` passed and is not used. Say it in the summary by name. If `[gate]` has no
  `connect`, ask the person once (each unit as it passes, or the switch at the end) and write the answer there before
  the next pin. What they said about one unit is not an answer for another.
- Only you commit, and only locally, with messages written the way the project writes its own (its rules, then
  `git log`) and no trailer unless its rules ask for one. Never push, never open a PR, never delete the original.
- Ask the person (and wait) for exactly what the skill's third rule lists, and whether to go on between
  units (unless `N` or `wave` was given). Nothing else: not the plan, not the hooks, not the cases. Keep each
  question with `cargo riir unit ask` before you ask it; the person keeps their answer with `cargo riir unit answer`, which the hooks
  refuse to you.
- Taking a pin back, also of a unit that passed (`cargo riir unit reopen <ids> --reason "…"`), is the person's step: ask
  them to run it. The hooks refuse it to you.

Finish with the summary of the last round and the output of `cargo riir next` (what is left).
