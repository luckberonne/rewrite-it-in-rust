# AGENTS.md

Instructions for coding agents. Two cases: **installing** these skills for a user, or **working on**
this repository.

## Installing the skills for a user

Prefer the installer that matches the user's agent:

- **Claude Code** — plugin with skills, slash commands and subagents:
  `claude plugin marketplace add luckberonne/rewrite-it-in-rust` then
  `claude plugin install riir@riir` (inside a session: `/plugin marketplace add luckberonne/rewrite-it-in-rust`
  and `/plugin install riir@riir`).
- **Any agent supported by skills.sh** (Codex, Cursor, Gemini CLI, GitHub Copilot, OpenCode, Windsurf, …):
  `npx skills add luckberonne/rewrite-it-in-rust` — it knows where each agent keeps its skills.
- **Manual fallback:** copy every folder under `skills/` into the agent's skills directory
  (Claude Code: `~/.claude/skills/` for the user, `.claude/skills/` for one project).
- **Optional CLI** used by the skills when present:
  `cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir` (needs a Rust toolchain).

After installing, tell the user to start with: "Should I rewrite this project in Rust?" or, in Claude
Code, `/riir:scan`.

## Working on this repository

Layout:

| Path | What |
|---|---|
| `skills/<name>/SKILL.md` | Agent Skills (frontmatter: `name` = directory, `description` ≤ 1024 chars, `license`, `metadata`; body < 500 lines) |
| `commands/*.md` | Claude Code slash commands (`/riir:<file>`) |
| `agents/*.md` | Claude Code subagents (`name` = file name) |
| `.claude-plugin/` | `plugin.json` + `marketplace.json` (plugin `riir`, source `./`) |
| `src/` | the `cargo riir` CLI (`scan`, `plan`, `crates`, `diff`, `audit`) |
| `data/crate-map.toml` | single source of truth for library → crate mappings |
| `skills/rust-crate-equivalents/references/crate-map.md` | generated from the TOML — never edit by hand |
| `examples/wordfreq/` | Python → Rust example with a parity corpus |
| `tests/repo.rs` | checks skills, commands, agents, manifests and the generated table |

Commands:

```bash
cargo fmt
cargo clippy --all-targets -- -D warnings
cargo test
cargo run -- crates --all --format markdown > skills/rust-crate-equivalents/references/crate-map.md
claude plugin validate .            # if the claude CLI is installed
```

Rules:

- Keep skills precise and tool-agnostic; the meme tone belongs in the README and CLI output, not in
  technical instructions. Verify every command, flag and API you write in a skill against current docs.
- `#![forbid(unsafe_code)]` stays. Keep `cargo riir audit .` at 🦀 CERTIFIED CRAB.
- When the version changes, bump `Cargo.toml` and `.claude-plugin/plugin.json` together (a test checks it).
- No network access or telemetry in the CLI.
