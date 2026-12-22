# cargo-riir

*Have you considered rewriting it in Rust?* `cargo-riir` scans any codebase and tells you whether a
Rust migration is worth it, writes a leaf-first migration plan, maps 1,200+ libraries to Rust crates,
proves a port with parity diffs (contract, generated inputs, JUnit for CI) and audits the result for
`unsafe`. It is also an MCP server for coding agents.

```bash
npm install -g cargo-riir
cargo riir scan ./legacy-app        # or: cargo-riir scan ./legacy-app
cargo riir setup                    # register the MCP server with your agent
```

This package runs a prebuilt binary that npm installs as an optional dependency for your platform:
Linux x64 and arm64 (static: any distribution, Alpine included), macOS on Apple Silicon and Windows
x64. Nothing is downloaded at run time. Elsewhere, build it with `cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir`.

Skills, the Claude Code plugin and the docs: https://github.com/luckberonne/rewrite-it-in-rust
