# Install: everything else

The short version is in the [README](../README.md#install). These are the other ways in.


**Any coding agent ([skills.sh](https://skills.sh): Claude Code, Codex, Cursor, Gemini CLI, Copilot, OpenCode, Windsurf, …)**

```bash
npx skills add luckberonne/rewrite-it-in-rust
```

The plugin adds 14 skills, 11 `/riir:*` commands and 4 agents; `npx skills add` installs the skills only.

**Just tell your agent**

```text
Install the Agent Skills from https://github.com/luckberonne/rewrite-it-in-rust (instructions in AGENTS.md)
```

**Manually**

```bash
git clone https://github.com/luckberonne/rewrite-it-in-rust
cp -r rewrite-it-in-rust/skills/* ~/.claude/skills/      # or your agent's skills directory
```

**The CLI** (optional: the skills work without it, they are just faster with it)

```bash
npm install -g cargo-riir           # prebuilt binary, no Rust toolchain needed
cargo binstall cargo-riir           # same binary, through cargo-binstall
cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir   # from source
nix run github:luckberonne/rewrite-it-in-rust -- --help   # with Nix flakes; or `nix profile install` it
cargo riir --help                   # or cargo-riir --help
```


Or grab a prebuilt binary for Linux (x86_64, ARM64), macOS (Apple Silicon) or Windows from
[Releases](https://github.com/luckberonne/rewrite-it-in-rust/releases/latest) and put `cargo-riir` on your `PATH`.
On Linux, npm and the GitHub action install the static build (`-musl`), which runs on any distribution, Alpine
included; cargo-binstall takes it where the `-gnu` one does not run. The `-gnu` archives scan a little faster
and need glibc 2.34 or newer (Ubuntu 22.04+, Debian 12+). Releases up to v0.5.3 only have those.

After v0.5.3, each file of a release comes with a signed record of the commit and the workflow that built it.
To check a download with the [GitHub CLI](https://cli.github.com):

```bash
gh attestation verify cargo-riir-vX.Y.Z-x86_64-unknown-linux-musl.tar.gz --repo luckberonne/rewrite-it-in-rust
```


**As an MCP server** (for agents that prefer tools to shell commands)

```bash
claude mcp add --scope user riir -- cargo-riir mcp   # `cargo riir setup` prints the line for Codex, Cursor, Gemini CLI and OpenCode
```

The agent gets `scan`, `plan`, `crates`, `status` and `audit` as tools: JSON for `scan`, `crates`,
`status` and `audit`, and Markdown for `plan`. Without `--allow-diff` the server only reads files
and opens no socket. `diff` always runs `./riir.toml`, so it is off unless you start the server
with `cargo-riir mcp --allow-diff`; even then the agent cannot pass commands, inputs or another
contract, only comparison flags.

It speaks the MCP revisions from 2024-11-05 to 2026-07-28: clients that open with `initialize` and
those of the newer revision, which has no handshake.
