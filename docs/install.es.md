# Instalación: el resto

> Traducción anterior de esta sección, movida desde el README. Las cifras pueden estar desactualizadas. La versión al día, en inglés, está en [install.md](install.md), [in-depth.md](in-depth.md) y [tribunal.md](tribunal.md).

## Instalación

**Claude Code (plugin: skills + comandos + agentes)**

```text
/plugin marketplace add luckberonne/rewrite-it-in-rust
/plugin install riir@riir
```

**Cualquier agente ([skills.sh](https://skills.sh))**

```bash
npx skills add luckberonne/rewrite-it-in-rust
```

**Pedíselo a tu agente**

```text
Instalá las Agent Skills de https://github.com/luckberonne/rewrite-it-in-rust (instrucciones en AGENTS.md)
```

**A mano**

```bash
git clone https://github.com/luckberonne/rewrite-it-in-rust
cp -r rewrite-it-in-rust/skills/* ~/.claude/skills/      # o la carpeta de skills de tu agente
```

**La CLI** (opcional: las skills funcionan sin ella, pero con ella van más rápido)

```bash
npm install -g cargo-riir           # binario precompilado, sin toolchain de Rust
cargo binstall cargo-riir           # el mismo binario, con cargo-binstall
cargo install --locked --git https://github.com/luckberonne/rewrite-it-in-rust cargo-riir   # desde el código
nix run github:luckberonne/rewrite-it-in-rust -- --help   # con flakes de Nix; o instalala con `nix profile install`
cargo riir --help                   # o cargo-riir --help
```

O bajá un binario precompilado para Linux (x86_64, ARM64), macOS (Apple Silicon) o Windows desde
[Releases](https://github.com/luckberonne/rewrite-it-in-rust/releases/latest) y poné `cargo-riir` en tu `PATH`.
En Linux, npm y la action de GitHub instalan la versión estática (`-musl`), que funciona en cualquier
distribución, también en Alpine; cargo-binstall la usa donde la `-gnu` no funciona. Los archivos `-gnu` escanean un poco más rápido y requieren glibc
2.34 o superior (Ubuntu 22.04+, Debian 12+). Hasta la v0.5.3 solo existen esos.

**Como servidor MCP** (para agentes que prefieren herramientas a comandos de shell)

```bash
claude mcp add --scope user riir -- cargo-riir mcp   # `cargo riir setup` muestra la línea para Codex, Cursor, Gemini CLI y OpenCode
```

El agente recibe `scan`, `plan`, `crates`, `status` y `audit` como herramientas: JSON para `scan`,
`crates`, `status` y `audit`, y Markdown para `plan`. Sin `--allow-diff`, el servidor solo lee
archivos y no abre ningún socket. `diff` siempre ejecuta `./riir.toml`, así que queda apagado salvo
que arranques el servidor con `cargo-riir mcp --allow-diff`; aun así el agente no puede pasar
comandos, inputs ni otro contrato, solo flags de comparación.

Habla las revisiones de MCP desde 2024-11-05 hasta 2026-07-28: clientes que empiezan con
`initialize` y los de la revisión nueva, que no tiene saludo inicial.

