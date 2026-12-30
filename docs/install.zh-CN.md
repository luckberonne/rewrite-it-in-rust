# 安装：其余方式

> 这一节原先的中文版，从 README 移到这里，数字可能已过时。最新的英文版见 [install.md](install.md)、[in-depth.md](in-depth.md) 和 [tribunal.md](tribunal.md)。

## 安装

**Claude Code（插件：技能 + 命令 + Agent）**

```text
/plugin marketplace add luckberonne/rewrite-it-in-rust
/plugin install riir@riir
```

**任意 Agent（[skills.sh](https://skills.sh)）**

```bash
npx skills add luckberonne/rewrite-it-in-rust
```

**命令行工具**（可选，技能没有它也能用）

```bash
npm install -g cargo-riir           # 预编译二进制，不需要 Rust 工具链
cargo binstall cargo-riir           # 同一个二进制，通过 cargo-binstall 安装
cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir   # 从源码编译
nix run github:luckberonne/rewrite-it-in-rust -- --help   # 使用 Nix flakes；也可以用 `nix profile install` 安装
```

也可以从 [Releases](https://github.com/luckberonne/rewrite-it-in-rust/releases/latest) 下载 Linux、macOS、Windows 的预编译版本。在 Linux 上，npm 和 GitHub Action 安装的是静态版本（`-musl`），可在任何发行版上运行，包括 Alpine；在 `-gnu` 版本无法运行的系统上，cargo-binstall 也会选用它。`-gnu` 版本扫描稍快，但需要 glibc 2.34 或更高（Ubuntu 22.04+、Debian 12+）。v0.5.3 及更早的版本只有 `-gnu`。

**MCP 服务器**（适合更喜欢调用工具而不是 shell 命令的 Agent）

```bash
claude mcp add --scope user riir -- cargo-riir mcp   # `cargo riir setup` 会打印 Codex、Cursor、Gemini CLI 和 OpenCode 的配置
```

Agent 会得到 `scan`、`plan`、`crates`、`status` 和 `audit` 这几个工具：`scan`、`crates`、`status`、
`audit` 返回 JSON，`plan` 返回 Markdown。未启用 `--allow-diff` 时，服务器只读取文件，不打开网络端口。
`diff` 始终执行 `./riir.toml`，因此默认关闭；即使启用 `--allow-diff`，Agent 也不能传入命令、输入
或其他契约，只能调整比较参数。

服务器支持 2024-11-05 至 2026-07-28 的 MCP 版本：既支持先发送 `initialize` 的客户端，也支持新版本中
不做握手的客户端。

