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
| `src/` | the `cargo riir` CLI (`scan`, `plan`, `init`, `crates`, `diff`, `status`, `audit`, `mcp`, `setup`); `riir.toml` is the parity contract `diff` reads |
| `src/diff/` | `diff`: `cases` (corpus, contract, fuzz) → `exec` (run both programs) → `compare` (rules) and `files` (what they write: `tree`, `written`, `watch`), or `recorded` instead of running the original → `console` and `report` (Markdown, JUnit); `src/evidence.rs` says what a match proves |
| `src/graph/` | the import graph behind `scan` and `plan`: one module per language (`extract` reads imports, `resolve` finds the unit they mean); `waves` orders the units |
| `data/crate-map.toml` | single source of truth for library → crate mappings |
| `skills/rust-crate-equivalents/references/crate-map.md` | generated from the TOML — never edit by hand |
| `examples/wordfreq/` | Python → Rust example with a parity corpus, a `riir.toml` and a parity test for `cargo mutants` |
| `examples/c-to-rust-jsmn/` | C → Rust example: jsmn behind its own header, with the upstream tests and `diff --fuzz` in four variants |
| `examples/js-to-rust-semver/` | JS → Rust example: npm `semver` against the crates that claim to match it, and a hand port that does |
| `examples/github-actions/riir.yml` | the workflow users copy as a parity gate |
| `site/` | `riir-site`, a dependency-free Rust binary that generates the GitHub Pages site (en, es, zh-CN) into `site/dist/` |
| `tests/repo.rs` | checks skills, commands, agents, manifests and the generated table |

Commands:

```bash
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
cargo run -- crates --all --format markdown > skills/rust-crate-equivalents/references/crate-map.md
cargo run -p riir-site              # regenerate the website into site/dist/ (gitignored)
claude plugin validate .            # if the claude CLI is installed
```

The site is plain static HTML written by `site/` (no JS framework, no external fonts, no
build-time downloads). Its stylesheet and script are Rust string constants in
`site/src/assets.rs`; keep `site/src/` Rust-only (a test checks it). `.github/workflows/pages.yml`
runs `riir-site` on pushes to `main` and deploys `site/dist/`; repository Settings → Pages must
use **GitHub Actions** as the source.

Rules:

- Keep skills precise and tool-agnostic; the meme tone belongs in the README and CLI output, not in
  technical instructions. Verify every command, flag and API you write in a skill against current docs.
- `#![forbid(unsafe_code)]` stays. Keep `cargo riir audit .` at 🦀 CERTIFIED CRAB.
- When the version changes, bump `Cargo.toml` and `.claude-plugin/plugin.json` together (a test checks it).
- No network access or telemetry in the CLI.
